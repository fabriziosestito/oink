//! Pictures through ratatui-image: Kitty, iTerm2, or Sixel when the
//! terminal has one of them. A terminal without a graphics protocol shows
//! the alt text instead, unless the player asks for the Unicode half
//! blocks. The cover and the dialog portraits draw through the same painter.

use image::{DynamicImage, RgbImage};
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::Frame;
use ratatui_image::picker::cap_parser::QueryStdioOptions;
use ratatui_image::picker::{Picker, ProtocolType};
use ratatui_image::protocol::StatefulProtocol;
use ratatui_image::{Resize, StatefulImage};

/// How long the probe waits for the terminal to answer. The replies arrive
/// in a few milliseconds on a local terminal; the window stays short
/// because a key pressed while the probe reads stdin is lost.
const PROBE_TIMEOUT_MS: i32 = 500;

/// How the player picks the protocol of the terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Images {
    /// Probe the terminal: a graphics protocol when it has one, the alt
    /// text otherwise.
    Auto,
    /// Never draw pictures: the alt text takes their place.
    Text,
    /// Draw every picture as Unicode half blocks, without the probe.
    Halfblocks,
}

/// One picture ready to draw.
pub struct Picture {
    protocol: StatefulProtocol,
}

/// What the player has for a picture: the bundle has none, a worker thread
/// is still decoding it, or it is ready. The view reserves the room of a
/// picture that is still loading, so the page does not shift when it lands.
pub enum Art<'a> {
    Missing,
    Loading,
    Ready(&'a mut Picture),
}

impl Picture {
    /// Draw the picture centered in `area`, scaled down to fit.
    pub fn render(&mut self, frame: &mut Frame, area: Rect) {
        let size = self.protocol.size_for(Resize::Fit(None), area.as_size());
        let width = size.width.min(area.width);
        let height = size.height.min(area.height);
        let centered = Rect {
            x: area.x + (area.width - width) / 2,
            y: area.y + (area.height - height) / 2,
            width,
            height,
        };
        frame.render_stateful_widget(StatefulImage::default(), centered, &mut self.protocol);
    }
}

/// The terminal probe: which graphics protocol the terminal speaks, and
/// whether pictures draw at all.
#[derive(Clone)]
pub struct Painter {
    picker: Picker,
    graphics: bool,
}

impl Painter {
    /// Decide how pictures draw. `Auto` asks the terminal, and a terminal
    /// without a graphics protocol falls back to the alt text. `Text`
    /// forces the alt text, and `Halfblocks` forces half blocks. The
    /// probe writes escape codes and reads the reply, so call it once
    /// after the alternate screen opens and before any event is read.
    pub fn probe(images: Images) -> Self {
        match images {
            Images::Text => Self::text(),
            Images::Halfblocks => Self::halfblocks(),
            Images::Auto => {
                let options = QueryStdioOptions {
                    timeout_ms: PROBE_TIMEOUT_MS,
                    ..QueryStdioOptions::default()
                };
                match Picker::from_query_stdio_with_options(options) {
                    Ok(picker) => {
                        // ratatui-image answers Halfblocks exactly when the
                        // terminal found no graphics protocol.
                        let graphics = picker.protocol_type() != ProtocolType::Halfblocks;
                        Self { picker, graphics }
                    }
                    Err(_) => Self::text(),
                }
            }
        }
    }

    /// The alt-text painter: no graphics protocol was found, or the player
    /// asked for text. Production never views a picture through it.
    fn text() -> Self {
        Self {
            picker: Picker::halfblocks(),
            graphics: false,
        }
    }

    /// The half-block painter: every picture draws as Unicode half blocks,
    /// without a probe.
    pub fn halfblocks() -> Self {
        Self {
            picker: Picker::halfblocks(),
            graphics: true,
        }
    }

    /// Whether the terminal draws pictures through a graphics protocol.
    /// Without one, the player shows the alt text instead.
    pub fn graphics(&self) -> bool {
        self.graphics
    }

    /// Whether the terminal blends a picture's transparency over its own
    /// background: the graphics protocols do, the half blocks do not.
    pub fn blends_alpha(&self) -> bool {
        self.picker.protocol_type() != ProtocolType::Halfblocks
    }

    pub fn half_blocks(&self) -> bool {
        self.picker.protocol_type() == ProtocolType::Halfblocks
    }

    pub fn cell_pixels(&self) -> (u32, u32) {
        let size = self.picker.font_size();
        (u32::from(size.width), u32::from(size.height))
    }

    /// Prepare `picture` for drawing.
    pub fn view(&self, picture: DynamicImage) -> Picture {
        Picture {
            protocol: self.picker.new_resize_protocol(picture),
        }
    }
}

pub fn paint_half_blocks(frame: &mut Frame, area: Rect, art: &RgbImage) {
    let width = area.width.min(art.width() as u16);
    let rows = area.height.min(art.height().div_ceil(2) as u16);
    for row in 0..rows {
        for column in 0..width {
            let x = u32::from(column);
            let y = u32::from(row) * 2;
            let upper = art.get_pixel(x, y).0;
            let lower = art
                .get_pixel_checked(x, y + 1)
                .map_or(upper, |pixel| pixel.0);
            if let Some(cell) = frame.buffer_mut().cell_mut((area.x + column, area.y + row)) {
                cell.set_symbol("▀")
                    .set_fg(Color::Rgb(upper[0], upper[1], upper[2]))
                    .set_bg(Color::Rgb(lower[0], lower[1], lower[2]));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn a_picture_draws_into_a_test_terminal() {
        let picture = image::DynamicImage::new_rgb8(4, 4);
        let picker = Picker::halfblocks();
        let mut picture = Picture {
            protocol: picker.new_resize_protocol(picture),
        };
        let mut terminal = Terminal::new(TestBackend::new(10, 6)).unwrap();
        terminal
            .draw(|frame| picture.render(frame, ratatui::layout::Rect::new(0, 0, 10, 6)))
            .unwrap();
    }

    #[test]
    fn the_text_choice_never_draws_and_halfblocks_always_draws() {
        assert!(!Painter::probe(Images::Text).graphics());
        assert!(Painter::halfblocks().graphics());
    }

    #[test]
    fn the_graphics_protocols_blend_alpha_and_the_half_blocks_do_not() {
        assert!(!Painter::probe(Images::Text).blends_alpha());
        assert!(!Painter::halfblocks().blends_alpha());
        // The picker for a terminal that answered the probe with Kitty: the
        // same shape, a protocol that blends.
        let mut picker = Picker::halfblocks();
        picker.set_protocol_type(ProtocolType::Kitty);
        let painter = Painter {
            picker,
            graphics: true,
        };
        assert!(painter.blends_alpha());
    }
}

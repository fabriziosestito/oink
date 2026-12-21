use std::path::{Path, PathBuf};

use image::imageops::{self, FilterType};
use image::{Rgb, RgbImage};
use oink_ui::MapView;
use ratatui::layout::Rect;
use ratatui::Frame;

use crate::picture::{paint_half_blocks, Painter, Picture};

const MIN_MARK_HALF_BLOCK_PIXELS: f32 = 8.0;
const MIN_MARK_SCREEN_PIXELS: f32 = 10.0;

pub struct MapArt {
    painter: Painter,
    dir: PathBuf,
    source: Option<(String, Option<RgbImage>)>,
    composed: Option<Composed>,
}

struct Composed {
    map: MapView,
    room: (u16, u16),
    drawn_cells: (u16, u16),
    art: Art,
}

enum Art {
    HalfBlocks(RgbImage),
    Protocol(Picture),
}

impl MapArt {
    pub fn new(dir: &Path, painter: Painter) -> Self {
        Self {
            painter,
            dir: dir.to_path_buf(),
            source: None,
            composed: None,
        }
    }

    pub fn can_draw(&self, map: &MapView) -> bool {
        self.painter.graphics() && map.image.is_some()
    }

    pub fn draw(&mut self, frame: &mut Frame, area: Rect, map: &MapView) -> u16 {
        if !self.can_draw(map) || area.width == 0 || area.height == 0 {
            return 0;
        }
        let room = (area.width, area.height);
        let fresh = self
            .composed
            .as_ref()
            .is_some_and(|composed| composed.map == *map && composed.room == room);
        if !fresh {
            self.composed = self.compose(map, room);
        }
        let Some(composed) = &mut self.composed else {
            return 0;
        };
        let (width, height) = composed.drawn_cells;
        let place = Rect {
            x: area.x + area.width.saturating_sub(width) / 2,
            y: area.y,
            width: width.min(area.width),
            height: height.min(area.height),
        };
        match &mut composed.art {
            Art::HalfBlocks(art) => paint_half_blocks(frame, place, art),
            Art::Protocol(picture) => picture.render(frame, place),
        }
        place.height
    }

    fn compose(&mut self, map: &MapView, (columns, rows): (u16, u16)) -> Option<Composed> {
        let path = map.image.as_deref()?;
        if self
            .source
            .as_ref()
            .is_none_or(|(cached, _)| cached != path)
        {
            let decoded = image::open(self.dir.join(path))
                .ok()
                .map(|image| image.into_rgb8());
            self.source = Some((path.to_owned(), decoded));
        }
        let source = self.source.as_ref()?.1.as_ref()?;
        let half_blocks = self.painter.half_blocks();
        let ((cell_width, cell_height), min_radius) = if half_blocks {
            ((1, 2), MIN_MARK_HALF_BLOCK_PIXELS)
        } else {
            (self.painter.cell_pixels(), MIN_MARK_SCREEN_PIXELS)
        };
        let (room_width, room_height) = (
            u32::from(columns) * cell_width,
            u32::from(rows) * cell_height,
        );
        let scale = f64::min(
            f64::from(room_width) / f64::from(source.width().max(1)),
            f64::from(room_height) / f64::from(source.height().max(1)),
        );
        let width = ((f64::from(source.width()) * scale) as u32).clamp(1, room_width);
        let height = ((f64::from(source.height()) * scale) as u32).clamp(1, room_height);
        let mut fitted = imageops::resize(source, width, height, FilterType::Triangle);
        oink_ui::map::draw_marks(width, height, min_radius, map, |x, y, value| {
            fitted.put_pixel(x, y, Rgb([value, value, value]));
        });
        let size = (
            u16::try_from(width.div_ceil(cell_width)).unwrap_or(columns),
            u16::try_from(height.div_ceil(cell_height)).unwrap_or(rows),
        );
        let art = if half_blocks {
            Art::HalfBlocks(fitted)
        } else {
            Art::Protocol(self.painter.view(image::DynamicImage::ImageRgb8(fitted)))
        };
        Some(Composed {
            map: map.clone(),
            room: (columns, rows),
            drawn_cells: size,
            art,
        })
    }
}

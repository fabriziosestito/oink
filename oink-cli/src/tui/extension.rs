//! The page of an extension: layout, drawing, and the movement of the focus.

use oink_core::extension::{Component, Entry, Piece};
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Text};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph, Widget};
use unicode_width::UnicodeWidthStr;

use super::theme::Theme;
use crate::wrap::wrap_plain;

const CELL_WIDTHS: std::ops::RangeInclusive<u16> = 4..=6;
const CELL_HEIGHT: u16 = 3;
const GAP: u16 = 2;

pub struct ExtensionView {
    page: Component,
    focus: Option<String>,
    /// Where the focus was drawn, so the nearest action takes over when the
    /// action itself goes away.
    focus_area: Rect,
    follow_focus: bool,
    scroll: u16,
    /// Where each action was drawn, in rows of the whole page.
    targets: Vec<(String, Rect)>,
    window: Rect,
}

impl ExtensionView {
    pub fn new(page: Component) -> Self {
        Self {
            page,
            focus: None,
            focus_area: Rect::ZERO,
            follow_focus: true,
            scroll: 0,
            targets: Vec::new(),
            window: Rect::ZERO,
        }
    }

    pub fn replace_page(&mut self, page: Component) {
        self.page = page;
        self.targets.clear();
    }

    pub fn focus(&self) -> Option<&str> {
        self.focus.as_deref()
    }

    pub fn scroll_by(&mut self, rows: i32) {
        self.follow_focus = false;
        self.scroll = self.scroll.saturating_add_signed(rows as i16);
    }

    /// Focus the action under the pointer. The last one drawn is on top.
    pub fn focus_at(&mut self, position: Position) -> bool {
        if !self.window.contains(position) {
            return false;
        }
        let inside = Position::new(
            position.x - self.window.x,
            position.y - self.window.y + self.scroll,
        );
        let Some((action, area)) = self
            .targets
            .iter()
            .rev()
            .find(|(_, area)| area.contains(inside))
        else {
            return false;
        };
        self.focus = Some(action.clone());
        self.focus_area = *area;
        true
    }

    /// Move the focus to the nearest action in one direction.
    pub fn move_focus(&mut self, across: i32, down: i32) {
        let (from_x, from_y) = center(self.focus_area);
        let nearest = self
            .targets
            .iter()
            .filter_map(|(action, area)| {
                let (x, y) = center(*area);
                let (x, y) = (x - from_x, y - from_y);
                let ahead = x * across + y * down;
                let aside = (x * down).abs() + (y * across).abs();
                (ahead > 0).then_some((ahead + 2 * aside, action, area))
            })
            .min_by_key(|(distance, ..)| *distance);
        if let Some((_, action, area)) = nearest {
            self.focus = Some(action.clone());
            self.focus_area = *area;
            self.follow_focus = true;
        }
    }

    pub fn draw(&mut self, buffer: &mut Buffer, window: Rect, theme: &Theme) {
        let width = window.width;
        let height = size(&self.page, width, *CELL_WIDTHS.end()).1.max(1);
        let mut canvas = Canvas {
            buffer: Buffer::empty(Rect::new(0, 0, width, height)),
            theme,
            focus: self.focus.clone(),
            targets: Vec::new(),
        };
        canvas.draw(
            &self.page,
            Rect::new(0, 0, width, height),
            *CELL_WIDTHS.end(),
        );
        let (x, y) = center(self.focus_area);
        let focused = canvas
            .targets
            .iter()
            .min_by_key(|(action, area)| {
                let (other_x, other_y) = center(*area);
                (
                    Some(action) != self.focus.as_ref(),
                    (x - other_x).abs() + (y - other_y).abs(),
                )
            })
            .cloned();
        let moved = focused.as_ref().map(|(action, _)| action) != self.focus.as_ref();
        (self.focus, self.focus_area) = match focused {
            Some((action, area)) => (Some(action), area),
            None => (None, Rect::ZERO),
        };
        if moved {
            canvas.targets.clear();
            canvas.buffer.reset();
            canvas.focus.clone_from(&self.focus);
            canvas.draw(
                &self.page,
                Rect::new(0, 0, width, height),
                *CELL_WIDTHS.end(),
            );
        }
        self.targets = canvas.targets;
        self.window = window;
        if self.follow_focus {
            let bottom = self.focus_area.bottom().saturating_sub(window.height);
            self.scroll = self.scroll.clamp(bottom, self.focus_area.y.max(bottom));
        }
        self.scroll = self.scroll.min(height.saturating_sub(window.height));
        for y in 0..window.height.min(height - self.scroll) {
            for x in 0..width {
                buffer[(window.x + x, window.y + y)] = canvas.buffer[(x, y + self.scroll)].clone();
            }
        }
    }
}

/// Twice the middle of an area. A cell is about twice as tall as it is wide,
/// so the rows count double.
fn center(area: Rect) -> (i32, i32) {
    (
        i32::from(area.x) * 2 + i32::from(area.width),
        (i32::from(area.y) * 2 + i32::from(area.height)) * 2,
    )
}

fn lines(text: &str, width: u16) -> Vec<String> {
    wrap_plain(text, usize::from(width.max(1)))
}

fn count(length: usize) -> u16 {
    u16::try_from(length).unwrap_or(u16::MAX)
}

fn text_size(text: &str, width: u16) -> (u16, u16) {
    let lines = lines(text, width);
    let widest = lines.iter().map(|line| line.width()).max().unwrap_or(0);
    (count(widest), count(lines.len()))
}

fn size(component: &Component, width: u16, cell: u16) -> (u16, u16) {
    match component {
        Component::Heading { text } | Component::Text { text, .. } => text_size(text, width),
        Component::Button { label, .. } => (count(label.width() + 4), 1),
        Component::Bar { .. } => (width, 1),
        Component::Picture { image, alt } => text_size(&picture_text(image, alt), width),
        Component::List { entries } => (width, count(entries.len())),
        Component::Board { columns, rows, .. } => (
            columns * board_cell(*columns, width, cell),
            rows * CELL_HEIGHT,
        ),
        Component::Column { children } => {
            let sizes = children.iter().map(|child| size(child, width, cell));
            let (widest, tallest) = sizes.fold((0, 0u16), |(widest, sum), (width, height)| {
                (widest.max(width), sum.saturating_add(height))
            });
            let gaps: u16 = children
                .windows(2)
                .map(|pair| gap(&pair[0], &pair[1]))
                .sum();
            (widest, tallest.saturating_add(gaps))
        }
        Component::Row { children } => match side_by_side(children, width) {
            Some(cell) => {
                let sizes = children.iter().map(|child| size(child, width, cell));
                let (sum, tallest) = sizes.fold((0, 0), |(sum, tallest), (width, height)| {
                    (sum + width + GAP, height.max(tallest))
                });
                (sum.saturating_sub(GAP), tallest)
            }
            None => children
                .iter()
                .map(|child| size(child, width, cell))
                .fold((0, 0), |(widest, sum), (width, height)| {
                    (widest.max(width), sum + height + 1)
                }),
        },
    }
}

/// The widest board cell that lets the children share one row, or `None` when
/// they have to stack.
fn side_by_side(children: &[Component], width: u16) -> Option<u16> {
    CELL_WIDTHS.rev().find(|cell| {
        let needed: u32 = children
            .iter()
            .map(|child| u32::from(size(child, width, *cell).0 + GAP))
            .sum();
        needed <= u32::from(width + GAP)
    })
}

fn board_cell(columns: u16, width: u16, cell: u16) -> u16 {
    cell.min(width / columns.max(1)).max(3)
}

/// Blank rows between two blocks of a column.
fn gap(above: &Component, below: &Component) -> u16 {
    let tight = matches!(
        (above, below),
        (Component::Heading { .. }, _)
            | (Component::Text { .. }, Component::Text { .. })
            | (Component::Bar { .. }, Component::Bar { .. })
            | (Component::Button { .. }, Component::Button { .. })
    );
    u16::from(!tight)
}

fn picture_text(image: &str, alt: &str) -> String {
    format!("[ {} ]", if alt.is_empty() { image } else { alt })
}

struct Canvas<'a> {
    buffer: Buffer,
    theme: &'a Theme,
    focus: Option<String>,
    targets: Vec<(String, Rect)>,
}

impl Canvas<'_> {
    fn draw(&mut self, component: &Component, area: Rect, cell: u16) {
        match component {
            Component::Heading { text } => self.text(text, area, self.theme.title),
            Component::Text { text, dim: false } => self.text(text, area, self.theme.prose),
            Component::Text { text, dim: true } => self.text(text, area, self.theme.hint),
            Component::Picture { image, alt } => {
                self.text(&picture_text(image, alt), area, self.theme.hint);
            }
            Component::Button { label, action } => {
                let width = count(label.width() + 4).min(area.width);
                let area = Rect {
                    width,
                    height: 1,
                    ..area
                };
                let style = self.target(Some(action), area, self.theme.choice);
                self.text(&format!("[ {label} ]"), area, style);
            }
            Component::Bar { label, value, max } => self.bar(label, *value, *max, area),
            Component::List { entries } => {
                for (entry, y) in entries.iter().zip(area.y..) {
                    self.entry(
                        entry,
                        Rect {
                            y,
                            height: 1,
                            ..area
                        },
                    );
                }
            }
            Component::Board {
                columns, pieces, ..
            } => {
                let cell = board_cell(*columns, area.width, cell);
                for piece in pieces {
                    self.piece(piece, area, cell);
                }
            }
            Component::Column { children } => {
                let mut y = area.y;
                for (index, child) in children.iter().enumerate() {
                    if index > 0 {
                        y += gap(&children[index - 1], child);
                    }
                    let (_, height) = size(child, area.width, cell);
                    self.draw(child, Rect { y, height, ..area }, cell);
                    y += height;
                }
            }
            Component::Row { children } => {
                let shared = side_by_side(children, area.width);
                let cell = shared.unwrap_or(cell);
                let (mut x, mut y) = (area.x, area.y);
                for child in children {
                    let (width, height) = size(child, area.width, cell);
                    self.draw(
                        child,
                        Rect {
                            x,
                            y,
                            width,
                            height,
                        },
                        cell,
                    );
                    match shared {
                        Some(_) => x += width + GAP,
                        None => y += height + 1,
                    }
                }
            }
        }
    }

    /// Record a target, and return the style for its state.
    fn target(&mut self, action: Option<&String>, area: Rect, style: Style) -> Style {
        let Some(action) = action else {
            return style;
        };
        self.targets.push((action.clone(), area));
        if self.focus.as_ref() == Some(action) {
            style.patch(self.theme.choice_selected)
        } else {
            style
        }
    }

    fn text(&mut self, text: &str, area: Rect, style: Style) {
        let lines: Vec<Line> = lines(text, area.width)
            .into_iter()
            .map(Line::from)
            .collect();
        Paragraph::new(Text::from(lines))
            .style(style)
            .render(area.intersection(self.buffer.area), &mut self.buffer);
    }

    fn bar(&mut self, label: &str, value: i32, max: i32, area: Rect) {
        const CELLS: i64 = 12;
        let full = if max > 0 {
            (i64::from(value.clamp(0, max)) * CELLS / i64::from(max)) as usize
        } else {
            0
        };
        let text = format!(
            "{label} {}{} {value}/{max}",
            "█".repeat(full),
            "░".repeat(CELLS as usize - full)
        );
        self.text(&text, area, self.theme.prose);
    }

    fn entry(&mut self, entry: &Entry, area: Rect) {
        let style = self.target(entry.action.as_ref(), area, self.theme.choice);
        let mark = if entry.selected { "▸ " } else { "  " };
        let detail = if entry.detail.is_empty() { "" } else { "  " };
        let text = format!("{mark}{}{detail}{}", entry.label, entry.detail);
        Line::styled(text, style).render(area.intersection(self.buffer.area), &mut self.buffer);
    }

    fn piece(&mut self, piece: &Piece, board: Rect, cell: u16) {
        let area = Rect {
            x: board.x + piece.x * cell,
            y: board.y + piece.y * CELL_HEIGHT,
            width: piece.width * cell,
            height: piece.height * CELL_HEIGHT,
        }
        .intersection(self.buffer.area);
        let (border, edge) = match (piece.selected, piece.dim) {
            (true, _) => (BorderType::Double, self.theme.condition),
            (false, true) => (BorderType::Plain, self.theme.rule),
            (false, false) => (BorderType::Plain, self.theme.prose),
        };
        let style = if piece.dim && piece.action.is_none() {
            self.theme.hint
        } else {
            self.theme.prose.add_modifier(Modifier::BOLD)
        };
        let style = self.target(piece.action.as_ref(), area, style);
        Clear.render(area, &mut self.buffer);
        let block = Block::bordered()
            .border_type(border)
            .border_style(edge)
            .style(style);
        let inner = block.inner(area);
        block.render(area, &mut self.buffer);
        let lines = lines(&piece.label, inner.width);
        let height = count(lines.len()).min(inner.height);
        let text = Rect {
            y: inner.y + (inner.height - height) / 2,
            height,
            ..inner
        };
        Paragraph::new(Text::from(
            lines.into_iter().map(Line::from).collect::<Vec<_>>(),
        ))
        .centered()
        .render(text, &mut self.buffer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::theme::Theme;

    fn view(page: serde_json::Value) -> ExtensionView {
        ExtensionView::new(serde_json::from_value(page).unwrap())
    }

    fn draw(view: &mut ExtensionView, width: u16, height: u16) -> String {
        let area = Rect::new(0, 0, width, height);
        let mut buffer = Buffer::empty(area);
        view.draw(&mut buffer, area, &Theme::monochrome());
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
                    + "\n"
            })
            .collect()
    }

    fn slots_and_button() -> ExtensionView {
        let slot = |x: u16, action: &str| serde_json::json!({ "x": x, "y": 0, "width": 1, "height": 1, "label": action, "action": action });
        view(serde_json::json!({ "type": "column", "children": [
            { "type": "board", "columns": 3, "rows": 1, "pieces": [slot(0, "a"), slot(1, "b"), slot(2, "c")] },
            { "type": "button", "label": "Again", "action": "c" },
        ]}))
    }

    #[test]
    fn the_arrow_keys_move_to_the_nearest_action() {
        let mut view = slots_and_button();
        draw(&mut view, 40, 10);
        assert_eq!(view.focus(), Some("a"));
        view.move_focus(1, 0);
        draw(&mut view, 40, 10);
        assert_eq!(view.focus(), Some("b"));
        view.move_focus(-1, 0);
        view.move_focus(-1, 0);
        assert_eq!(view.focus(), Some("a"));
    }

    #[test]
    fn two_controls_can_share_an_action() {
        let mut view = slots_and_button();
        draw(&mut view, 40, 10);
        view.move_focus(0, 1);
        draw(&mut view, 40, 10);
        assert_eq!(view.focus(), Some("c"));
        view.move_focus(0, -1);
        assert_eq!(view.focus(), Some("a"));
    }

    #[test]
    fn a_narrow_row_stacks_and_the_page_follows_the_focus() {
        let board = |label: &str| {
            serde_json::json!({ "type": "board", "columns": 4, "rows": 2, "pieces": [
                { "x": 0, "y": 0, "width": 4, "height": 2, "label": label, "action": label },
            ]})
        };
        let mut view =
            view(serde_json::json!({ "type": "row", "children": [board("Worn"), board("Bag")] }));
        let wide = draw(&mut view, 60, 7);
        assert!(wide.contains("Worn") && wide.contains("Bag"), "{wide}");
        let narrow = draw(&mut view, 24, 7);
        assert!(
            narrow.contains("Worn") && !narrow.contains("Bag"),
            "{narrow}"
        );
        view.move_focus(0, 1);
        let moved = draw(&mut view, 24, 7);
        assert!(moved.contains("Bag"), "{moved}");
    }
}

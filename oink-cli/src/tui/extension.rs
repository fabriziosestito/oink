//! The page of an extension: layout, drawing, and the movement of the focus.

use oink_core::extension::{Component, Entry, Piece};
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Text};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph, Widget};
use unicode_width::UnicodeWidthStr;

use super::app::Action;
use super::theme::Theme;
use crate::wrap::wrap_plain;

const NARROWEST_CELL: u16 = 4;
/// The widest board cell. A cell above `SMALL_CELL` has to fit the window.
const WIDEST_CELL: u16 = 12;
const SMALL_CELL: u16 = 6;
const GAP: u16 = 2;
const PICTURE_SIZE: (u16, u16) = (30, 10);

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
    /// The pictures that the last frame has room for, by their place on the
    /// screen.
    pictures: Vec<(String, Rect)>,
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
            pictures: Vec::new(),
        }
    }

    pub fn pictures(&self) -> &[(String, Rect)] {
        &self.pictures
    }

    pub fn replace_page(&mut self, page: Component) {
        self.page = page;
        self.targets.clear();
    }

    pub fn focus(&self) -> Option<&str> {
        self.focus.as_deref()
    }

    /// Move the focus or the page. Returns true when the reader selected the
    /// action that has the focus.
    pub fn update(&mut self, action: &Action) -> bool {
        match *action {
            Action::Up => self.move_focus(0, -1),
            Action::Down => self.move_focus(0, 1),
            Action::Left => self.move_focus(-1, 0),
            Action::Right => self.move_focus(1, 0),
            Action::ScrollUp(rows) => self.scroll_by(-i32::from(rows)),
            Action::ScrollDown(rows) => self.scroll_by(i32::from(rows)),
            Action::PageUp => self.scroll_by(-10),
            Action::PageDown => self.scroll_by(10),
            Action::Hover(position) => {
                self.focus_at(position);
            }
            Action::Click(position) => return self.focus_at(position),
            Action::Confirm => return true,
            _ => {}
        }
        false
    }

    fn scroll_by(&mut self, rows: i32) {
        self.follow_focus = false;
        self.scroll = self.scroll.saturating_add_signed(rows as i16);
    }

    /// Focus the action under the pointer. The last one drawn is on top.
    fn focus_at(&mut self, position: Position) -> bool {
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
    fn move_focus(&mut self, across: i32, down: i32) {
        let (from_x, from_y) = center(self.focus_area);
        let nearest = self
            .targets
            .iter()
            .filter_map(|(action, area)| {
                let (x, y) = center(*area);
                let (x, y) = (x - from_x, y - from_y);
                let same_columns =
                    area.x < self.focus_area.right() && self.focus_area.x < area.right();
                let same_rows =
                    area.y < self.focus_area.bottom() && self.focus_area.y < area.bottom();
                // A wide button below a cell is not beside it, even when its
                // middle is a little to one side.
                if same_columns != same_rows && same_columns == (across != 0) {
                    return None;
                }
                let ahead = x * across + y * down;
                let aside = (x * down).abs() + (y * across).abs();
                // Buttons of different widths in one column have their middles
                // apart, so that counts only between equally near ones.
                let in_line = same_columns && down != 0 || same_rows && across != 0;
                let distance = ahead + if in_line { 0 } else { 2 * aside };
                (ahead > 0).then_some((distance, aside, action, area))
            })
            .min_by_key(|(distance, aside, ..)| (*distance, *aside));
        if let Some((_, _, action, area)) = nearest {
            self.focus = Some(action.clone());
            self.focus_area = *area;
            self.follow_focus = true;
        }
    }

    /// Draw the page. With `graphics`, the caller draws `pictures` on top.
    pub fn draw(&mut self, buffer: &mut Buffer, window: Rect, theme: &Theme, graphics: bool) {
        let width = window.width;
        let cell = (SMALL_CELL..=WIDEST_CELL)
            .rev()
            .find(|cell| size(&self.page, width, *cell, graphics).1 <= window.height)
            .unwrap_or(SMALL_CELL);
        let height = size(&self.page, width, cell, graphics).1.max(1);
        let mut canvas = Canvas {
            buffer: Buffer::empty(Rect::new(0, 0, width, height)),
            theme,
            focus: self.focus.clone(),
            targets: Vec::new(),
            pictures: Vec::new(),
            graphics,
        };
        canvas.draw(&self.page, Rect::new(0, 0, width, height), cell);
        let (x, y) = center(self.focus_area);
        let nearest = canvas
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
        // A new page starts at its first action.
        let focused = match self.focus {
            Some(_) => nearest,
            None => canvas.targets.first().cloned(),
        };
        let moved = focused.as_ref().map(|(action, _)| action) != self.focus.as_ref();
        (self.focus, self.focus_area) = match focused {
            Some((action, area)) => (Some(action), area),
            None => (None, Rect::ZERO),
        };
        if moved {
            canvas.targets.clear();
            canvas.pictures.clear();
            canvas.buffer.reset();
            canvas.focus.clone_from(&self.focus);
            canvas.draw(&self.page, Rect::new(0, 0, width, height), cell);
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
        let scroll = self.scroll;
        self.pictures = canvas
            .pictures
            .into_iter()
            .filter(|(_, area)| area.y >= scroll && area.bottom() <= scroll + window.height)
            .map(|(name, area)| {
                let place = Rect {
                    x: window.x + area.x,
                    y: window.y + area.y - scroll,
                    ..area
                };
                (name, place)
            })
            .collect();
    }
}

const BAR_CELLS: usize = 12;

/// The rows of a board cell, which keep it about square.
fn cell_height(cell: u16) -> u16 {
    (cell / 2).max(3)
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

fn size(component: &Component, width: u16, cell: u16, graphics: bool) -> (u16, u16) {
    match component {
        Component::Heading { text } | Component::Text { text, .. } => text_size(text, width),
        Component::Button { label, .. } => (count(label.width() + 4), 1),
        Component::Bar { label, value, max } => {
            let needed = count(label.width() + BAR_CELLS + format!("  {value}/{max}").len());
            (needed.min(width), 1)
        }
        Component::Picture { .. } if graphics => (width.min(PICTURE_SIZE.0), PICTURE_SIZE.1),
        Component::Picture { image, alt } => text_size(&picture_text(image, alt), width),
        Component::List { entries } => (width, count(entries.len())),
        Component::Board { columns, rows, .. } => {
            let cell = board_cell(*columns, width, cell);
            (columns * cell, rows * cell_height(cell))
        }
        Component::Column { children } => {
            let sizes = children
                .iter()
                .map(|child| size(child, width, cell, graphics));
            let (widest, tallest) = sizes.fold((0, 0u16), |(widest, sum), (width, height)| {
                (widest.max(width), sum.saturating_add(height))
            });
            let gaps: u16 = children
                .windows(2)
                .map(|pair| gap(&pair[0], &pair[1]))
                .sum();
            (widest, tallest.saturating_add(gaps))
        }
        Component::Row { children } => match side_by_side(children, width, cell, graphics) {
            Some(cell) => {
                let sizes = children
                    .iter()
                    .map(|child| size(child, width, cell, graphics));
                let (sum, tallest) = sizes.fold((0, 0), |(sum, tallest), (width, height)| {
                    (sum + width + GAP, height.max(tallest))
                });
                (sum.saturating_sub(GAP), tallest)
            }
            None => children
                .iter()
                .map(|child| size(child, width, cell, graphics))
                .fold((0, 0), |(widest, sum), (width, height)| {
                    (widest.max(width), sum + height + 1)
                }),
        },
    }
}

/// The widest board cell that lets the children share one row, or `None` when
/// they have to stack.
fn side_by_side(children: &[Component], width: u16, widest: u16, graphics: bool) -> Option<u16> {
    (NARROWEST_CELL..=widest).rev().find(|cell| {
        let needed: u32 = children
            .iter()
            .map(|child| u32::from(size(child, width, *cell, graphics).0 + GAP))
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
    pictures: Vec<(String, Rect)>,
    graphics: bool,
}

impl Canvas<'_> {
    fn draw(&mut self, component: &Component, area: Rect, cell: u16) {
        match component {
            Component::Heading { text } => self.text(text, area, self.theme.title),
            Component::Text { text, dim: false } => self.text(text, area, self.theme.prose),
            Component::Text { text, dim: true } => self.text(text, area, self.theme.hint),
            Component::Picture { image, alt } => {
                self.text(&picture_text(image, alt), area, self.theme.hint);
                self.picture(image, area);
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
                    let (_, height) = size(child, area.width, cell, self.graphics);
                    self.draw(child, Rect { y, height, ..area }, cell);
                    y += height;
                }
            }
            Component::Row { children } => {
                let shared = side_by_side(children, area.width, cell, self.graphics);
                let cell = shared.unwrap_or(cell);
                let (mut x, mut y) = (area.x, area.y);
                for child in children {
                    let (width, height) = size(child, area.width, cell, self.graphics);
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

    fn picture(&mut self, image: &str, area: Rect) {
        if self.graphics {
            self.pictures.push((image.to_string(), area));
        }
    }

    fn bar(&mut self, label: &str, value: i32, max: i32, area: Rect) {
        let full = if max > 0 {
            (i64::from(value.clamp(0, max)) * BAR_CELLS as i64 / i64::from(max)) as usize
        } else {
            0
        };
        let text = format!(
            "{label} {}{} {value}/{max}",
            "█".repeat(full),
            "░".repeat(BAR_CELLS - full)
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
            y: board.y + piece.y * cell_height(cell),
            width: piece.width * cell,
            height: piece.height * cell_height(cell),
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
        if let Some(image) = piece.image.as_ref().filter(|_| inner.height > 1) {
            self.picture(image, inner);
        }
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
        view.draw(&mut buffer, area, &Theme::monochrome(), false);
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
    fn a_picture_draws_only_when_all_of_it_is_in_the_window() {
        let piece = |y: u16, image: &str| serde_json::json!({ "x": 0, "y": y, "width": 2, "height": 2, "label": image, "image": image, "action": image });
        let mut view = view(
            serde_json::json!({ "type": "board", "columns": 2, "rows": 4, "pieces": [piece(0, "a.png"), piece(2, "b.png")] }),
        );
        let window = Rect::new(3, 1, 20, 9);
        let mut buffer = Buffer::empty(Rect::new(0, 0, 30, 12));
        view.draw(&mut buffer, window, &Theme::monochrome(), true);
        assert_eq!(
            view.pictures(),
            [("a.png".to_string(), Rect::new(4, 2, 10, 4))]
        );
        view.move_focus(0, 1);
        view.draw(&mut buffer, window, &Theme::monochrome(), true);
        assert_eq!(
            view.pictures(),
            [("b.png".to_string(), Rect::new(4, 5, 10, 4))]
        );
        view.draw(&mut buffer, window, &Theme::monochrome(), false);
        assert!(view.pictures().is_empty(), "text mode keeps the names");
    }

    #[test]
    fn down_visits_each_button_of_a_column() {
        let labels = [
            "A very long first button",
            "Ward",
            "Gather",
            "Drink a potion",
            "Leave",
        ];
        let buttons: Vec<_> = labels
            .iter()
            .map(|label| serde_json::json!({ "type": "button", "label": label, "action": label }))
            .collect();
        let page = serde_json::json!({ "type": "column", "children": buttons });
        let mut view = ExtensionView::new(serde_json::from_value(page).unwrap());
        draw(&mut view, 40, 10);
        for label in labels {
            assert_eq!(view.focus(), Some(label));
            view.update(&Action::Down);
        }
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

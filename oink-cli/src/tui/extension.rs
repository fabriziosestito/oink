//! The page of an extension: layout, drawing, and the movement of the focus.

use std::cell::RefCell;
use std::collections::HashMap;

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
/// A longer page is cut, so a script cannot fill the memory.
const TALLEST_PAGE: u16 = 6000;

pub struct ExtensionView {
    page: Component,
    focus: Option<String>,
    /// Where the focus was drawn, so the nearest action takes over when the
    /// action itself goes away.
    focus_area: Rect,
    /// Its place among the targets, because two can have the same action.
    focus_index: usize,
    follow_focus: bool,
    scroll: u16,
    /// Where each action was drawn, in rows of the whole page.
    targets: Vec<(String, Rect)>,
    /// The pieces without an action, each with the number of targets drawn
    /// before it, which it covers.
    covers: Vec<(usize, Rect)>,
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
            focus_index: 0,
            follow_focus: true,
            scroll: 0,
            targets: Vec::new(),
            covers: Vec::new(),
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
            // A new page has no targets until it is drawn.
            Action::Confirm => return !self.targets.is_empty(),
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
        let Some((index, (action, area))) = self
            .targets
            .iter()
            .enumerate()
            .rev()
            .find(|(_, (_, area))| area.contains(inside))
        else {
            return false;
        };
        let covered = |(below, area): &(usize, Rect)| index < *below && area.contains(inside);
        if self.covers.iter().any(covered) {
            return false;
        }
        self.focus = Some(action.clone());
        self.focus_area = *area;
        self.focus_index = index;
        true
    }

    /// Move the focus to the nearest action in one direction.
    fn move_focus(&mut self, across: i32, down: i32) {
        let (from_x, from_y) = center(self.focus_area);
        let current = self.focus_index;
        let nearest = self
            .targets
            .iter()
            .enumerate()
            .filter_map(|(index, (action, area))| {
                let (x, y) = center(*area);
                let (x, y) = (x - from_x, y - from_y);
                // Pieces with the same middle follow each other in drawing order.
                if (x, y) == (0, 0) {
                    if *area == self.focus_area && Some(action) == self.focus.as_ref() {
                        return None;
                    }
                    let behind = if across + down > 0 {
                        index.checked_sub(current)
                    } else {
                        current.checked_sub(index)
                    };
                    let steps = behind.filter(|steps| *steps > 0)?;
                    return Some((0, count(steps).into(), index, action, area));
                }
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
                (ahead > 0).then_some((distance, aside, index, action, area))
            })
            .min_by_key(|(distance, aside, _, _, area)| (*distance, *aside, area.area()));
        // A piece in the middle of a larger one is in no other direction.
        let same_middle = || {
            let others = self.targets.iter().enumerate();
            others
                .filter(|(_, (_, area))| *area != self.focus_area)
                .find(|(_, (_, area))| center(*area) == (from_x, from_y))
                .map(|(index, (action, area))| (0, 0, index, action, area))
        };
        if let Some((_, _, index, action, area)) = nearest.or_else(same_middle) {
            self.focus = Some(action.clone());
            self.focus_area = *area;
            self.focus_index = index;
            self.follow_focus = true;
        }
    }

    /// Draw the page. With `graphics`, the caller draws `pictures` on top.
    pub fn draw(&mut self, buffer: &mut Buffer, window: Rect, theme: &Theme, graphics: bool) {
        let width = window.width;
        let known = &Sizes::new(graphics);
        let cell = (SMALL_CELL..=WIDEST_CELL)
            .rev()
            .find(|cell| size(&self.page, width, *cell, known).1 <= window.height)
            .unwrap_or(SMALL_CELL);
        let height = size(&self.page, width, cell, known)
            .1
            .clamp(1, TALLEST_PAGE);
        let mut canvas = Canvas {
            buffer: Buffer::empty(Rect::new(0, 0, width, height)),
            theme,
            focus: self.focus.clone(),
            targets: Vec::new(),
            covers: Vec::new(),
            pictures: Vec::new(),
            known,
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
                    *area != self.focus_area,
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
        let focused = |(action, area): &(String, Rect)| {
            Some(action) == self.focus.as_ref() && *area == self.focus_area
        };
        if !canvas.targets.get(self.focus_index).is_some_and(focused) {
            self.focus_index = canvas.targets.iter().position(focused).unwrap_or(0);
        }
        if moved {
            canvas.targets.clear();
            canvas.covers.clear();
            canvas.pictures.clear();
            canvas.buffer.reset();
            canvas.focus.clone_from(&self.focus);
            canvas.draw(&self.page, Rect::new(0, 0, width, height), cell);
        }
        self.targets = canvas.targets;
        self.covers = canvas.covers;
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
    let width = usize::from(width.max(1));
    text.split('\n')
        .flat_map(|line| {
            let mut lines = wrap_plain(line, width);
            if lines.is_empty() {
                lines.push(String::new());
            }
            lines
        })
        .collect()
}

fn count(length: usize) -> u16 {
    u16::try_from(length).unwrap_or(u16::MAX)
}

fn text_size(text: &str, width: u16) -> (u16, u16) {
    let lines = lines(text, width);
    let widest = lines.iter().map(|line| line.width()).max().unwrap_or(0);
    (count(widest), count(lines.len()))
}

type Measured = HashMap<(*const Component, u16, u16), (u16, u16)>;

/// The sizes measured for one frame. Nested rows ask for the same ones again
/// for each width of a board cell.
struct Sizes {
    graphics: bool,
    known: RefCell<Measured>,
}

impl Sizes {
    fn new(graphics: bool) -> Self {
        Self {
            graphics,
            known: RefCell::default(),
        }
    }
}

fn size(component: &Component, width: u16, cell: u16, known: &Sizes) -> (u16, u16) {
    let key = (std::ptr::from_ref(component), width, cell);
    if let Some(size) = known.known.borrow().get(&key) {
        return *size;
    }
    let size = measure(component, width, cell, known);
    known.known.borrow_mut().insert(key, size);
    size
}

fn measure(component: &Component, width: u16, cell: u16, known: &Sizes) -> (u16, u16) {
    match component {
        Component::Heading { text } | Component::Text { text, .. } => text_size(text, width),
        Component::Button { label, .. } => text_size(&button_text(label), width),
        Component::Bar { label, value, max } => {
            let needed = count(label.width() + BAR_CELLS + format!("  {value}/{max}").len());
            (needed.min(width), 1)
        }
        Component::Picture { .. } if known.graphics => (width.min(PICTURE_SIZE.0), PICTURE_SIZE.1),
        Component::Picture { image, alt } => text_size(&picture_text(image, alt), width),
        Component::List { entries } => {
            let rows = entries
                .iter()
                .map(|entry| count(entry_lines(entry, width).len()));
            (width, rows.fold(0, u16::saturating_add))
        }
        Component::Board { columns, rows, .. } => {
            let cell = board_cell(*columns, width, cell);
            (columns * cell, rows * cell_height(cell))
        }
        Component::Column { children } => {
            let sizes = children.iter().map(|child| size(child, width, cell, known));
            let (widest, tallest) = sizes.fold((0, 0u16), |(widest, sum), (width, height)| {
                (widest.max(width), sum.saturating_add(height))
            });
            let gaps: u16 = children
                .windows(2)
                .map(|pair| gap(&pair[0], &pair[1]))
                .sum();
            (widest, tallest.saturating_add(gaps))
        }
        Component::Row { children } => match side_by_side(children, width, cell, known) {
            Some(cell) => {
                let sizes = children.iter().map(|child| size(child, width, cell, known));
                let (sum, tallest) = sizes.fold((0, 0), |(sum, tallest), (width, height)| {
                    (sum + width + GAP, height.max(tallest))
                });
                (sum.saturating_sub(GAP), tallest)
            }
            None => children
                .iter()
                .map(|child| size(child, width, cell, known))
                .fold((0, 0u16), |(widest, sum), (width, height)| {
                    (
                        widest.max(width),
                        sum.saturating_add(height).saturating_add(1),
                    )
                }),
        },
    }
}

/// The widest board cell that lets the children share one row, or `None` when
/// they have to stack.
fn side_by_side(children: &[Component], width: u16, widest: u16, known: &Sizes) -> Option<u16> {
    (NARROWEST_CELL..=widest).rev().find(|cell| {
        let needed: u32 = children
            .iter()
            .map(|child| u32::from(size(child, width, *cell, known).0) + u32::from(GAP))
            .sum();
        needed <= u32::from(width) + u32::from(GAP)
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

fn button_text(label: &str) -> String {
    format!("[ {label} ]")
}

/// The mark, then the label and the detail, wrapped beside the mark.
fn entry_lines(entry: &Entry, width: u16) -> Vec<String> {
    let gap = if entry.detail.is_empty() { "" } else { "  " };
    let text = format!("{}{gap}{}", entry.label, entry.detail);
    let room = width.saturating_sub(2).max(1);
    let wrapped = if text.width() <= usize::from(room) {
        vec![text]
    } else {
        lines(&text, room)
    };
    let mark = if entry.selected { "▸ " } else { "  " };
    let marks = std::iter::once(mark).chain(std::iter::repeat("  "));
    marks
        .zip(wrapped)
        .map(|(mark, line)| format!("{mark}{line}"))
        .collect()
}

fn picture_text(image: &str, alt: &str) -> String {
    format!("[ {} ]", if alt.is_empty() { image } else { alt })
}

struct Canvas<'a> {
    buffer: Buffer,
    theme: &'a Theme,
    focus: Option<String>,
    targets: Vec<(String, Rect)>,
    covers: Vec<(usize, Rect)>,
    pictures: Vec<(String, Rect)>,
    known: &'a Sizes,
}

impl Canvas<'_> {
    fn draw(&mut self, component: &Component, area: Rect, cell: u16) {
        if area.y >= self.buffer.area.bottom() {
            return;
        }
        match component {
            Component::Heading { text } => self.text(text, area, self.theme.title),
            Component::Text { text, dim: false } => self.text(text, area, self.theme.prose),
            Component::Text { text, dim: true } => self.text(text, area, self.theme.hint),
            Component::Picture { image, alt } => {
                self.text(&picture_text(image, alt), area, self.theme.hint);
                self.picture(image, area);
            }
            Component::Button { label, action } => {
                let text = button_text(label);
                let (width, height) = text_size(&text, area.width);
                let area = Rect {
                    width: width.min(area.width),
                    height,
                    ..area
                };
                let style = self.target(Some(action), area, self.theme.choice);
                self.text(&text, area, style);
            }
            Component::Bar { label, value, max } => self.bar(label, *value, *max, area),
            Component::List { entries } => {
                let mut y = area.y;
                for entry in entries {
                    let lines = entry_lines(entry, area.width);
                    let height = count(lines.len());
                    let area = Rect { y, height, ..area };
                    let style = self.target(entry.action.as_ref(), area, self.theme.choice);
                    let lines: Vec<Line> = lines.into_iter().map(Line::from).collect();
                    Paragraph::new(Text::from(lines))
                        .style(style)
                        .render(area.intersection(self.buffer.area), &mut self.buffer);
                    y = y.saturating_add(height);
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
                        y = y.saturating_add(gap(&children[index - 1], child));
                    }
                    let (_, height) = size(child, area.width, cell, self.known);
                    self.draw(child, Rect { y, height, ..area }, cell);
                    y = y.saturating_add(height);
                }
            }
            Component::Row { children } => {
                let shared = side_by_side(children, area.width, cell, self.known);
                let cell = shared.unwrap_or(cell);
                let (mut x, mut y) = (area.x, area.y);
                for child in children {
                    let (width, height) = size(child, area.width, cell, self.known);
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
                        None => y = y.saturating_add(height).saturating_add(1),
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
        if area.intersection(self.buffer.area).is_empty() {
            return style;
        }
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
        if self.known.graphics {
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
        if piece.action.is_none() {
            self.covers.push((self.targets.len(), area));
        }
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
    fn the_arrow_keys_reach_each_piece_of_a_pile() {
        let piece = |at: u16, side: u16, action: &str| serde_json::json!({ "x": at, "y": at, "width": side, "height": side, "action": action });
        let mut view = view(
            serde_json::json!({ "type": "board", "columns": 6, "rows": 6, "pieces": [
                piece(0, 6, "table"), piece(1, 4, "cloth"), piece(2, 2, "card"),
            ]}),
        );
        draw(&mut view, 60, 20);
        let mut seen = vec![view.focus().unwrap().to_string()];
        for _ in 0..2 {
            view.move_focus(1, 0);
            seen.push(view.focus().unwrap().to_string());
        }
        assert_eq!(seen, ["table", "cloth", "card"]);
        view.move_focus(-1, 0);
        assert_eq!(view.focus(), Some("cloth"));
    }

    #[test]
    fn two_pieces_with_one_action_do_not_hold_the_focus() {
        let piece = |x: u16, action: &str| serde_json::json!({ "x": x, "y": 0, "width": 1, "height": 1, "action": action });
        for pile in [vec!["a", "a"], vec!["a", "b", "a"]] {
            let mut pieces: Vec<_> = pile.iter().map(|action| piece(0, action)).collect();
            pieces.push(piece(1, "side"));
            let mut view = view(
                serde_json::json!({ "type": "board", "columns": 2, "rows": 1, "pieces": pieces }),
            );
            draw(&mut view, 40, 10);
            for _ in 0..pile.len() {
                view.move_focus(1, 0);
                draw(&mut view, 40, 10);
            }
            assert_eq!(view.focus(), Some("side"), "{pile:?}");
        }
    }

    #[test]
    fn a_card_and_its_icon_with_one_action_do_not_hold_the_focus() {
        let piece = |x: u16, y: u16, width: u16, height: u16, action: &str| serde_json::json!({ "x": x, "y": y, "width": width, "height": height, "action": action });
        let mut view = view(
            serde_json::json!({ "type": "board", "columns": 7, "rows": 4, "pieces": [
                piece(0, 0, 3, 4, "one"), piece(1, 1, 1, 2, "one"),
                piece(4, 0, 3, 4, "two"), piece(5, 1, 1, 2, "two"),
            ]}),
        );
        draw(&mut view, 80, 20);
        for _ in 0..2 {
            view.move_focus(1, 0);
            draw(&mut view, 80, 20);
        }
        assert_eq!(view.focus(), Some("two"));
    }

    #[test]
    fn a_text_keeps_its_lines_and_an_entry_its_indent() {
        let mut view = view(serde_json::json!({ "type": "column", "children": [
            { "type": "text", "text": "one\ntwo\n\nthree" },
            { "type": "list", "entries": [
                { "label": "Alpha", "detail": "one", "action": "a", "selected": true },
                { "label": "Beta", "detail": "two", "action": "b" },
                { "label": "", "action": "c" },
            ]},
        ]}));
        let shown = draw(&mut view, 20, 12);
        let rows: Vec<&str> = shown.lines().map(str::trim_end).collect();
        assert_eq!(
            rows[..7],
            ["one", "two", "", "three", "", "▸ Alpha  one", "  Beta  two"]
        );
        assert_eq!(view.targets.len(), 3);
    }

    #[test]
    fn a_long_label_shows_in_full() {
        let label = "word ".repeat(30) + "end";
        let mut view = view(serde_json::json!({ "type": "column", "children": [
            { "type": "button", "label": label, "action": "go" },
            { "type": "list", "entries": [{ "label": label, "detail": "last", "action": "on" }] },
        ]}));
        let shown = draw(&mut view, 40, 20);
        assert_eq!(shown.matches("end").count(), 2, "{shown}");
        assert!(shown.contains("last"), "{shown}");
    }

    #[test]
    fn a_piece_without_an_action_keeps_a_click_from_the_piece_under_it() {
        let mut view = view(
            serde_json::json!({ "type": "board", "columns": 4, "rows": 2, "pieces": [
                { "x": 0, "y": 0, "width": 3, "height": 2, "label": "Under", "action": "under" },
                { "x": 2, "y": 0, "width": 2, "height": 2, "label": "Lid" },
            ]}),
        );
        draw(&mut view, 48, 12);
        let cell = view.targets[0].1.width / 3;
        assert!(!view.update(&Action::Click(Position::new(cell * 5 / 2, 2))));
        assert!(view.update(&Action::Click(Position::new(cell, 2))));
    }

    #[test]
    fn a_piece_in_the_middle_of_another_gets_the_focus() {
        let piece = |x: u16, y: u16, side: u16, action: &str| serde_json::json!({ "x": x, "y": y, "width": side, "height": side, "label": action, "action": action });
        let mut view = view(
            serde_json::json!({ "type": "board", "columns": 4, "rows": 4, "pieces": [
                piece(0, 0, 4, "table"), piece(1, 1, 2, "card"), piece(3, 3, 1, "coin"),
            ]}),
        );
        draw(&mut view, 48, 24);
        assert_eq!(view.focus(), Some("table"));
        view.update(&Action::Left);
        assert_eq!(view.focus(), Some("card"));
    }

    #[test]
    fn a_new_page_takes_no_key_before_it_is_drawn() {
        let mut view = slots_and_button();
        draw(&mut view, 40, 10);
        assert!(view.update(&Action::Confirm));
        view.replace_page(Component::Text {
            text: "Done".into(),
            dim: false,
        });
        assert!(!view.update(&Action::Confirm));
    }

    #[test]
    fn a_page_of_many_boards_or_nested_rows_draws_in_time() {
        let board = serde_json::json!({ "type": "board", "columns": 1, "rows": 24, "pieces": [] });
        let boards = vec![board.clone(); 590];
        let mut nested = board;
        for _ in 0..7 {
            nested = serde_json::json!({ "type": "row", "children": [nested, { "type": "text", "text": "x" }] });
        }
        let start = std::time::Instant::now();
        for page in [
            serde_json::json!({ "type": "column", "children": boards }),
            serde_json::json!({ "type": "row", "children": boards }),
            nested,
        ] {
            draw(&mut view(page), 80, 24);
        }
        assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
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

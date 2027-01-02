//! The page of an extension, split over the two screens.
//!
//! The reading page takes what the reader only reads: the text, the bars, and
//! the pictures. The touch page takes what answers a tap: the boards, the
//! lists, and the buttons, with the heading that stands right above each.

use oink_core::extension::{Entry, Piece};
use oink_core::Component;

use crate::c2d::*;
use crate::story::{self, Look, Mark};
use crate::{
    dotted_line, draw_picture_in, draw_span, fit_text, push_block, rect_solid, row_lines,
    small_name, wrap_pieces, Action, Face, PageBlock, PageLine, Rig, Span, BODY, INK,
    LINES_PER_PAGE, LINE_H, MUTED_INK, PAPER, PROSE_MAX_W, ROW_BOTTOM, ROW_MAX_LINES, ROW_TEXT_X,
    ROW_TOP, ROW_X0, ROW_X1, RULE, SCALE, SCALE_HINT, WASH,
};

const WIDTH: f32 = ROW_X1 - ROW_X0;
const HEIGHT: f32 = ROW_BOTTOM - ROW_TOP;
const GAP: f32 = 6.0;
const BOARD_GAP: f32 = 8.0;
const TITLE_H: f32 = 17.0;
const ROW_PAD: f32 = 6.0;
const PICTURE_PAD: f32 = 2.0;
const PAGER_H: f32 = 26.0;
/// The room that the boards leave for the rows of their page: always one row,
/// so a board keeps its size when its first key appears, and no more than
/// this.
const MAX_ROWS_H: f32 = 120.0;
/// A larger cell would only waste the page.
const MAX_CELL: f32 = 44.0;
/// The lines that a picture takes on the reading page.
pub const PICTURE_SLOTS: usize = 10;
/// The smallest scale of a piece label that the hint face keeps readable.
const MIN_LABEL_SCALE: f32 = 0.33;

pub struct Page {
    pub lines: Vec<PageLine>,
    screens: Vec<Vec<Target>>,
    /// The keys that turn the reading page, below every touch page.
    turns: Vec<Target>,
    actions: Vec<String>,
}

#[derive(Clone, Copy)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    /// The room for a picture inside the line around the box.
    fn picture_size(&self) -> (u32, u32) {
        (
            (self.w - 2.0 * PICTURE_PAD).max(1.0) as u32,
            (self.h - 2.0 * PICTURE_PAD).max(1.0) as u32,
        )
    }

    fn holds(&self, (x, y): (f32, f32)) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
}

/// One thing on the touch page.
struct Target {
    rect: Rect,
    shape: Shape,
    action: Option<Action>,
}

enum Shape {
    Title(String),
    Row { lines: Vec<String>, selected: bool },
    Piece { piece: Piece, label: Label },
    Pager(&'static str),
}

/// The lines of a piece label at the scale that fits its box.
#[derive(Default)]
struct Label {
    lines: Vec<String>,
    scale: f32,
    /// True when some of the text has no room.
    cut: bool,
}

/// Targets that stay together, placed from the top left corner of the group.
#[derive(Default)]
struct Group {
    targets: Vec<Target>,
    height: f32,
}

struct Board {
    title: Option<String>,
    columns: u16,
    rows: u16,
    pieces: Vec<Piece>,
}

enum Part {
    Heading(String),
    Text(String, Look),
    Bar(String, i32, i32),
    Picture(String, String),
    List(Vec<Entry>),
    Boards(Vec<Board>),
}

impl Part {
    fn answers_taps(&self) -> bool {
        match self {
            Self::Boards(_) => true,
            Self::List(entries) => entries.iter().any(|entry| entry.action.is_some()),
            _ => false,
        }
    }
}

/// Lists the parts of a page from top to bottom. Boards that stand side by
/// side stay together.
fn flatten(component: Component, parts: &mut Vec<Part>) {
    match component {
        Component::Heading { text } => parts.push(Part::Heading(text)),
        Component::Text { text, dim } => {
            parts.push(Part::Text(
                text,
                if dim { story::HINT } else { Look::default() },
            ));
        }
        Component::Button { label, action } => parts.push(Part::List(vec![Entry {
            label,
            detail: String::new(),
            action: Some(action),
            selected: false,
        }])),
        Component::Bar { label, value, max } => parts.push(Part::Bar(label, value, max)),
        Component::Picture { image, alt } => parts.push(Part::Picture(image, alt)),
        Component::List { entries } => parts.push(Part::List(entries)),
        Component::Column { children } => {
            for child in children {
                flatten(child, parts);
            }
        }
        Component::Row { children } => {
            let start = parts.len();
            for child in children {
                flatten(child, parts);
            }
            join_boards(parts, start);
        }
        Component::Board {
            columns,
            rows,
            pieces,
        } => parts.push(Part::Boards(vec![Board {
            title: None,
            columns,
            rows,
            pieces,
        }])),
    }
}

/// Makes one part of the boards of a row, when the row holds nothing but
/// boards and their headings.
fn join_boards(parts: &mut Vec<Part>, start: usize) {
    let mut expect_board = false;
    for part in &parts[start..] {
        match part {
            Part::Heading(_) if !expect_board => expect_board = true,
            Part::Boards(_) => expect_board = false,
            _ => return,
        }
    }
    if expect_board || parts.len() == start {
        return;
    }
    let mut boards = Vec::new();
    let mut title = None;
    for part in parts.drain(start..) {
        match part {
            Part::Heading(text) => title = Some(text),
            Part::Boards(mut joined) => {
                if let (Some(first), Some(text)) = (joined.first_mut(), title.take()) {
                    first.title = Some(text);
                }
                boards.append(&mut joined);
            }
            _ => {}
        }
    }
    parts.push(Part::Boards(boards));
}

impl Page {
    /// Lays out the page. `before` and `after` are the lines around it on the
    /// reading page, and `has_picture` tells which pictures the game carries.
    pub unsafe fn new(
        rig: &Rig,
        component: &Component,
        before: &[PageLine],
        after: &[PageLine],
        has_picture: &dyn Fn(&str) -> bool,
    ) -> Self {
        let lay_out = |turns| {
            let mut page =
                Self::lay_out(rig, component.clone(), before.to_vec(), has_picture, turns);
            page.lines.extend_from_slice(after);
            page
        };
        let page = lay_out(false);
        if page.lines.len() > LINES_PER_PAGE {
            return lay_out(true);
        }
        page
    }

    /// `turns` keeps room for the keys that turn the reading page.
    unsafe fn lay_out(
        rig: &Rig,
        component: Component,
        mut lines: Vec<PageLine>,
        has_picture: &dyn Fn(&str) -> bool,
        turns: bool,
    ) -> Self {
        let page_height = if turns { HEIGHT - PAGER_H } else { HEIGHT };
        let mut parts = Vec::new();
        flatten(component, &mut parts);
        let board_room =
            page_height - rows_height(rig, &parts).clamp(LINE_H + ROW_PAD * 2.0 + GAP, MAX_ROWS_H);
        let mut actions = Vec::new();
        let mut groups: Vec<Group> = Vec::new();
        let mut title: Option<String> = None;
        let mut parts = parts.into_iter().peekable();
        while let Some(part) = parts.next() {
            match part {
                Part::Heading(text) => {
                    if parts.peek().is_some_and(Part::answers_taps) {
                        if rig.width(Face::Body, &text, SCALE) > WIDTH {
                            push_text(rig, &mut lines, &text, Look::default(), true);
                        }
                        title = Some(text);
                    } else {
                        push_text(rig, &mut lines, &text, Look::default(), true);
                    }
                }
                Part::Text(text, look) => push_text(rig, &mut lines, &text, look, false),
                Part::Bar(label, value, max) => push_bar(rig, &mut lines, &label, value, max),
                Part::Picture(name, alt) => {
                    if has_picture(&name) {
                        space(&mut lines);
                        push_block(
                            &mut lines,
                            PICTURE_SLOTS,
                            PageLine::block(PageBlock::Picture { name }),
                        );
                    } else if !alt.is_empty() {
                        push_text(rig, &mut lines, &format!("[ {alt} ]"), story::HINT, false);
                    }
                }
                Part::List(entries) => {
                    if entries.iter().all(|entry| entry.action.is_none()) {
                        for entry in entries {
                            let look = if entry.selected {
                                story::BOLD
                            } else {
                                Look::default()
                            };
                            push_text(rig, &mut lines, &entry_text(&entry), look, false);
                        }
                        continue;
                    }
                    for entry in entries {
                        let mut group = titled(title.take());
                        let text = row_lines(rig, &entry_text(&entry), ROW_MAX_LINES);
                        let h = text.len() as f32 * LINE_H + ROW_PAD * 2.0;
                        group.targets.push(Target {
                            rect: Rect {
                                x: 0.0,
                                y: group.height,
                                w: WIDTH,
                                h,
                            },
                            shape: Shape::Row {
                                lines: text,
                                selected: entry.selected,
                            },
                            action: entry.action.map(|action| keep(&mut actions, action)),
                        });
                        group.height += h;
                        groups.push(group);
                    }
                }
                Part::Boards(boards) => {
                    let group = titled(title.take());
                    groups.push(place_boards(
                        rig,
                        group,
                        boards,
                        board_room,
                        has_picture,
                        &mut actions,
                        &mut lines,
                    ));
                }
            }
        }
        Self {
            lines,
            screens: into_screens(groups, page_height),
            turns: Vec::new(),
            actions,
        }
    }

    /// Shows the keys for the other pages of the reading page.
    pub fn set_turns(&mut self, page: usize, pages: usize) {
        self.turns = pager(
            ROW_BOTTOM - PAGER_H,
            (page > 0).then_some(("← Previous page", Action::PageBack)),
            (page + 1 < pages).then_some(("Next page →", Action::PageForward)),
        );
    }

    pub fn action(&self, index: usize) -> Option<&str> {
        self.actions.get(index).map(String::as_str)
    }

    pub fn last_screen(&self) -> usize {
        self.screens.len().saturating_sub(1)
    }

    /// The pictures of one touch page with the sizes of their boxes, for the
    /// loader.
    pub fn pictures(&self, screen: usize) -> Vec<(&str, (u32, u32))> {
        self.targets(screen)
            .into_iter()
            .filter_map(|target| match &target.shape {
                Shape::Piece { piece, .. } => {
                    Some((piece.image.as_deref()?, target.rect.picture_size()))
                }
                _ => None,
            })
            .collect()
    }

    fn targets(&self, screen: usize) -> Vec<&Target> {
        let shown = self.screens.get(screen).into_iter().flatten();
        shown.chain(&self.turns).collect()
    }

    /// The action under a tap. A later piece covers an earlier one, also when
    /// it has no action.
    pub fn hit(&self, screen: usize, at: (f32, f32)) -> Option<Action> {
        self.targets(screen)
            .into_iter()
            .rev()
            .find(|target| target.rect.holds(at))
            .and_then(|target| target.action)
    }

    pub unsafe fn draw(
        &self,
        rig: &Rig,
        screen: usize,
        touch: Option<(f32, f32)>,
        pictures: &crate::images::Cache,
    ) {
        let targets = self.targets(screen);
        let pressed = touch.and_then(|at| {
            targets
                .iter()
                .rposition(|target| target.rect.holds(at))
                .filter(|index| targets[*index].action.is_some())
        });
        // Each piece takes its own depth, because a later one covers the
        // earlier ones.
        let step = (0.3 / targets.len().max(1) as f32).min(0.002);
        for (index, target) in targets.iter().enumerate() {
            let pressed = pressed == Some(index);
            let z = 0.55 + step * index as f32;
            match &target.shape {
                Shape::Title(text) => draw_title(rig, text, target.rect),
                Shape::Row { lines, selected } => {
                    let next = targets.get(index + 1).map(|next| &next.shape);
                    draw_row(
                        rig,
                        lines,
                        target,
                        *selected || pressed,
                        matches!(next, Some(Shape::Row { .. })),
                    );
                }
                Shape::Piece { piece, label } => {
                    let image = piece.image.as_deref().and_then(|name| {
                        pictures
                            .peek(&small_name(name, target.rect.picture_size()))
                            .or_else(|| pictures.peek(name))
                    });
                    draw_piece(rig, piece, label, target.rect, image, pressed, (z, step));
                }
                Shape::Pager(text) => {
                    if pressed {
                        fill(target.rect, 0.5, WASH);
                    }
                    let w = rig.width(Face::Body, text, SCALE);
                    let span = Span {
                        text: (*text).to_owned(),
                        look: Look::default(),
                        x: 0.0,
                    };
                    let x = target.rect.x + (target.rect.w - w) / 2.0;
                    draw_span(rig, &span, x, target.rect.y + 6.0, INK);
                }
            }
        }
    }
}

/// The height of the rows that answer a tap, with their titles.
unsafe fn rows_height(rig: &Rig, parts: &[Part]) -> f32 {
    let mut height = 0.0;
    for (index, part) in parts.iter().enumerate() {
        let Part::List(entries) = part else { continue };
        if !part.answers_taps() {
            continue;
        }
        if index > 0 && matches!(parts[index - 1], Part::Heading(_)) {
            height += TITLE_H;
        }
        for entry in entries {
            let lines = row_lines(rig, &entry_text(entry), ROW_MAX_LINES).len();
            height += lines as f32 * LINE_H + ROW_PAD * 2.0 + GAP;
        }
    }
    height
}

/// Stores the action of a target, and returns what a tap on it does.
fn keep(actions: &mut Vec<String>, action: String) -> Action {
    actions.push(action);
    Action::Extension(actions.len() - 1)
}

fn entry_text(entry: &Entry) -> String {
    if entry.detail.is_empty() {
        entry.label.clone()
    } else {
        format!("{}, {}", entry.label, entry.detail)
    }
}

fn space(lines: &mut Vec<PageLine>) {
    if !lines.is_empty() {
        lines.push(PageLine::plain("", false));
    }
}

unsafe fn push_text(rig: &Rig, lines: &mut Vec<PageLine>, text: &str, look: Look, heading: bool) {
    space(lines);
    let look = if heading { story::BOLD } else { look };
    for line in text.split('\n') {
        if line.trim().is_empty() {
            lines.push(PageLine::plain("", false));
        } else {
            lines.extend(text_lines(rig, line, look, heading));
        }
    }
}

unsafe fn text_lines(rig: &Rig, text: &str, look: Look, heading: bool) -> Vec<PageLine> {
    let piece = story::Piece {
        text: text.to_owned(),
        look,
    };
    wrap_pieces(rig, &[piece], SCALE, PROSE_MAX_W)
        .into_iter()
        .map(|spans| PageLine {
            spans,
            heading,
            mark: None::<Mark>,
            indent: 0.0,
            block: None,
        })
        .collect()
}

/// A bar takes two lines: its label and its numbers, then the bar.
unsafe fn push_bar(rig: &Rig, lines: &mut Vec<PageLine>, label: &str, value: i32, max: i32) {
    space(lines);
    let numbers = format!("{value} / {max}");
    let numbers_x = PROSE_MAX_W - rig.width(Face::Body, &numbers, SCALE);
    let (label, _) = fit_text(rig, Face::Body, label, SCALE, SCALE, numbers_x - 8.0);
    let mut line = PageLine::plain(label, false);
    line.spans.push(Span {
        text: numbers,
        look: Look::default(),
        x: numbers_x,
    });
    line.block = Some(PageBlock::Bar { value, max });
    push_block(lines, 2, line);
}

fn titled(title: Option<String>) -> Group {
    let mut group = Group::default();
    if let Some(text) = title {
        group.targets.push(title_target(text, 0.0, 0.0, WIDTH));
        group.height = TITLE_H;
    }
    group
}

fn title_target(text: String, x: f32, y: f32, w: f32) -> Target {
    Target {
        rect: Rect {
            x,
            y,
            w,
            h: TITLE_H,
        },
        shape: Shape::Title(text),
        action: None,
    }
}

/// The largest cell for these boards side by side, and for one below the
/// other.
fn cell_sizes(boards: &[Board], room: f32) -> (f32, f32) {
    let titles = boards.iter().filter(|board| board.title.is_some()).count() as f32;
    let gaps = boards.len().saturating_sub(1) as f32;
    let columns = || boards.iter().map(|board| f32::from(board.columns));
    let rows = || boards.iter().map(|board| f32::from(board.rows));
    let beside = ((WIDTH - BOARD_GAP * gaps) / columns().sum::<f32>())
        .min((room - TITLE_H * titles.min(1.0)) / rows().fold(1.0, f32::max));
    let below = (WIDTH / columns().fold(1.0, f32::max))
        .min((room - TITLE_H * titles - GAP * gaps) / rows().sum::<f32>());
    (beside.min(MAX_CELL), below.min(MAX_CELL))
}

unsafe fn place_boards(
    rig: &Rig,
    mut group: Group,
    boards: Vec<Board>,
    room: f32,
    has_picture: &dyn Fn(&str) -> bool,
    actions: &mut Vec<String>,
    lines: &mut Vec<PageLine>,
) -> Group {
    let (beside, below) = cell_sizes(&boards, room - group.height);
    let side_by_side = beside >= below;
    let cell = beside.max(below).floor().max(1.0);
    let total: f32 = boards
        .iter()
        .map(|board| f32::from(board.columns) * cell)
        .sum::<f32>()
        + BOARD_GAP * boards.len().saturating_sub(1) as f32;
    let has_title = boards.iter().any(|board| board.title.is_some());
    let mut x = ((WIDTH - total) / 2.0).max(0.0).floor();
    let mut y = group.height;
    let mut bottom = y;
    for board in boards {
        let w = f32::from(board.columns) * cell;
        if !side_by_side {
            x = ((WIDTH - w) / 2.0).max(0.0).floor();
        }
        let titled = board.title.is_some();
        if let Some(text) = board.title {
            if w < WIDTH && rig.width(Face::Body, &text, SCALE) > w {
                push_text(rig, lines, &text, Look::default(), true);
            }
            group.targets.push(title_target(text, x, y, w));
        }
        let top = if titled || (side_by_side && has_title) {
            y + TITLE_H
        } else {
            y
        };
        for mut piece in board.pieces {
            let rect = Rect {
                x: x + f32::from(piece.x) * cell,
                y: top + f32::from(piece.y) * cell,
                w: f32::from(piece.width) * cell,
                h: f32::from(piece.height) * cell,
            };
            piece.image = piece.image.filter(|name| has_picture(name));
            let label = piece_label(rig, &piece.label, rect);
            if label.cut && piece.image.is_none() {
                push_text(rig, lines, &piece.label, Look::default(), false);
            }
            let action = piece.action.take().map(|action| keep(actions, action));
            group.targets.push(Target {
                rect,
                shape: Shape::Piece { piece, label },
                action,
            });
        }
        let end = top + f32::from(board.rows) * cell;
        bottom = bottom.max(end);
        if side_by_side {
            x += w + BOARD_GAP;
        } else {
            y = end + GAP;
        }
    }
    group.height = bottom;
    group
}

/// Wraps a label into the box of its piece, at the largest scale that holds
/// all of it.
unsafe fn piece_label(rig: &Rig, text: &str, rect: Rect) -> Label {
    if text.is_empty() {
        return Label::default();
    }
    let room = (rect.w - 4.0).max(1.0);
    let mut label = Label::default();
    for scale in [SCALE_HINT, 0.36, MIN_LABEL_SCALE] {
        let most = (((rect.h - 2.0) / (30.0 * scale)) as usize).max(1);
        let mut lines: Vec<String> = Vec::new();
        for word in text.split_whitespace() {
            match lines.last_mut() {
                Some(line) if rig.width(Face::Hint, &format!("{line} {word}"), scale) <= room => {
                    line.push(' ');
                    line.push_str(word);
                }
                _ => lines.push(word.to_owned()),
            }
        }
        let wide = lines
            .iter()
            .any(|line| rig.width(Face::Hint, line, scale) > room);
        label = Label {
            cut: wide || lines.len() > most,
            lines,
            scale,
        };
        if !label.cut {
            return label;
        }
        label.lines.truncate(most);
    }
    for line in &mut label.lines {
        *line = fit_text(rig, Face::Hint, line, label.scale, label.scale, room).0;
    }
    label
}

/// Fills the touch pages from the top. A page that is not the only one keeps
/// a line for the keys that turn it.
fn into_screens(groups: Vec<Group>, height: f32) -> Vec<Vec<Target>> {
    let total = groups.iter().map(|group| group.height).sum::<f32>()
        + GAP * groups.len().saturating_sub(1) as f32;
    let room = if total <= height {
        height
    } else {
        height - PAGER_H
    };
    let mut screens: Vec<Vec<Target>> = Vec::new();
    let mut y = 0.0;
    for group in groups {
        if screens.is_empty() || y + group.height > room {
            screens.push(Vec::new());
            y = 0.0;
        }
        if let Some(screen) = screens.last_mut() {
            screen.extend(group.targets.into_iter().map(|mut target| {
                target.rect.x += ROW_X0;
                target.rect.y += ROW_TOP + y;
                target
            }));
        }
        y += group.height + GAP;
    }
    let last = screens.len().saturating_sub(1);
    for (index, screen) in screens.iter_mut().enumerate() {
        screen.extend(pager(
            ROW_TOP + height - PAGER_H,
            (index > 0).then_some(("← Back", Action::LessParts)),
            (index < last).then_some(("More →", Action::MoreParts)),
        ));
    }
    screens
}

/// Two keys side by side.
fn pager(
    y: f32,
    back: Option<(&'static str, Action)>,
    next: Option<(&'static str, Action)>,
) -> Vec<Target> {
    let w = WIDTH / 2.0;
    let key = |key: Option<(&'static str, Action)>, x| {
        key.map(|(text, action)| Target {
            rect: Rect {
                x,
                y,
                w,
                h: PAGER_H,
            },
            shape: Shape::Pager(text),
            action: Some(action),
        })
    };
    [key(back, ROW_X0), key(next, ROW_X0 + w)]
        .into_iter()
        .flatten()
        .collect()
}

unsafe fn fill(rect: Rect, z: f32, color: u32) {
    rect_solid(rect.x, rect.y, z, rect.w, rect.h, color);
}

unsafe fn outline(rect: Rect, z: f32, line: f32, color: u32) {
    let Rect { x, y, w, h } = rect;
    for (left, top, width, height) in [
        (x, y, w, line),
        (x, y + h - line, w, line),
        (x, y, line, h),
        (x + w - line, y, line, h),
    ] {
        rect_solid(left, top, z, width, height, color);
    }
}

unsafe fn draw_title(rig: &Rig, text: &str, rect: Rect) {
    let (text, _) = fit_text(rig, Face::Body, text, SCALE, SCALE, rect.w);
    let span = Span {
        text,
        look: story::BOLD,
        x: 0.0,
    };
    draw_span(rig, &span, rect.x, rect.y, INK);
}

unsafe fn draw_row(rig: &Rig, lines: &[String], target: &Target, washed: bool, rule: bool) {
    let rect = target.rect;
    if washed {
        fill(rect, 0.5, WASH);
    }
    let color = if target.action.is_some() {
        INK
    } else {
        MUTED_INK
    };
    let mut y = rect.y + ROW_PAD;
    for line in lines {
        if target.action.is_some() {
            let w = rig.width(Face::Body, line, SCALE);
            rect_solid(ROW_TEXT_X, y + LINE_H - 1.0, 0.55, w, 1.0, RULE);
        }
        let span = Span {
            text: line.clone(),
            look: Look::default(),
            x: 0.0,
        };
        draw_span(rig, &span, ROW_TEXT_X, y, color);
        y += LINE_H;
    }
    if rule {
        dotted_line(ROW_X0, ROW_X1, rect.y + rect.h + GAP / 2.0, RULE);
    }
}

unsafe fn draw_piece(
    rig: &Rig,
    piece: &Piece,
    label: &Label,
    rect: Rect,
    image: Option<&crate::images::Image>,
    pressed: bool,
    (z, step): (f32, f32),
) {
    let paper = if pressed || piece.selected {
        WASH
    } else {
        PAPER
    };
    if !piece.dim || pressed {
        fill(rect, z, paper);
    }
    if let Some(image) = image {
        let (w, h) = rect.picture_size();
        draw_picture_in(
            image,
            (rect.x + PICTURE_PAD, rect.y + PICTURE_PAD),
            (w as f32, h as f32),
            z + step * 0.3,
        );
    } else {
        let line_h = 30.0 * label.scale;
        let mut y = rect.y + (rect.h - line_h * label.lines.len() as f32) / 2.0;
        for line in &label.lines {
            let w = rig.width(Face::Hint, line, label.scale);
            let text = rig.parse(line, Face::Hint);
            let scale = rig.draw_scale(Face::Hint, line, label.scale);
            C2D_DrawText(
                &text,
                C2D_WITH_COLOR,
                rect.x + (rect.w - w) / 2.0,
                y,
                z + step * 0.3,
                scale,
                scale,
                if piece.dim { MUTED_INK } else { BODY },
            );
            y += line_h;
        }
    }
    let (line, color) = if piece.selected {
        (2.0, INK)
    } else if piece.dim {
        (1.0, RULE)
    } else {
        (1.0, MUTED_INK)
    };
    outline(rect, z + step * 0.6, line, color);
}

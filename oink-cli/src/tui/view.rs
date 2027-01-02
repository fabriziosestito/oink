//! Drawing: a header with the title, the page column, and a footer with the
//! status bar. The view also records where the choices landed and how far
//! the prose can scroll, so the state can answer clicks and keys.

use oink_ui::{TextStyle, View};
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Text};
use ratatui::widgets::{
    Block, Borders, Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
};
use ratatui::Frame;
use std::collections::BTreeMap;

use crate::picture::{paint_half_blocks, Art, Picture};
use crate::wrap;
use oink_bundle::THE_END;

use super::app::{App, Screen, Side, Status};
use super::dice::{self, DiceArt};
use super::extension::ExtensionView;
use super::map::MapArt;
use super::text;
use super::theme::Theme;
use super::Loader;

pub struct ComposedArt {
    pub dice: DiceArt,
    pub map: MapArt,
    /// The pictures on the pages of extensions.
    pub pages: Loader,
}

impl ComposedArt {
    pub fn new(dir: &std::path::Path, painter: &crate::picture::Painter) -> Self {
        Self {
            dice: DiceArt::new(painter.clone()),
            map: MapArt::new(dir, painter.clone()),
            pages: Loader::new(dir, painter.clone()),
        }
    }
}

/// Cells kept free on each side of the column.
const MARGIN: u16 = 2;
/// Rows kept for the prose when the choices are tall.
const MIN_PROSE_ROWS: u16 = 3;

pub fn draw(
    frame: &mut Frame,
    app: &mut App,
    theme: &Theme,
    cover: Option<&mut Picture>,
    portrait: Art,
    image: Art,
    composed: &mut ComposedArt,
) {
    let area = frame.area();
    if area.height < 6 || area.width < 2 * MARGIN + 4 {
        // No row was drawn, so every hit target from the previous frame is
        // stale. Clear them all, or a click where a menu row or inventory
        // item used to be still activates it.
        app.choice_areas.clear();
        app.menu_areas.clear();
        app.item_areas.clear();
        app.button_areas.clear();
        app.record_areas.clear();
        app.combat_areas.clear();
        app.pick_areas.clear();
        app.hovered = None;
        frame.render_widget(Paragraph::new("Window too small").style(theme.hint), area);
        return;
    }
    app.button_areas.clear();
    let header_height = if app.top_bar.hidden { 1 } else { 2 };
    let footer_height = if app.bottom_bar.hidden { 0 } else { 2 };
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(header_height),
        Constraint::Min(1),
        Constraint::Length(footer_height),
    ])
    .areas(area);
    let title = match app.screen {
        Screen::Cover => String::new(),
        Screen::Panel(View::Sheet) => "Sheet".to_string(),
        Screen::Panel(View::Map) => app.map_title(),
        Screen::Panel(View::Inventory) => "Inventory".to_string(),
        Screen::Panel(View::Log) => "Log".to_string(),
        Screen::Panel(_) => String::new(),
        Screen::Menu => "Menu".to_string(),
        Screen::Item => app.detail_title(),
        Screen::Dice => app
            .dice_check()
            .map(|check| format!("{} check", check.ability))
            .unwrap_or_default(),
        Screen::Combat => app
            .combat
            .as_ref()
            .map(|view| view.enemy.name.clone())
            .unwrap_or_else(|| "Combat".to_string()),
        Screen::CombatPick(kind) => kind.title().to_string(),
        Screen::Page | Screen::End | Screen::Extension => app.title.clone(),
    };
    draw_header(frame, header, &title, app, theme);
    let column = column(body);
    match app.screen {
        Screen::Cover => draw_cover(frame, column, app, theme, cover),
        Screen::Panel(View::Map) => draw_map(frame, column, app, theme, &mut composed.map),
        Screen::Extension => {
            if let Some(view) = &mut app.story_extension {
                draw_extension(frame, column, view, theme, &mut composed.pages);
            }
        }
        Screen::Panel(View::Inventory) if app.extension.is_some() => {
            if let Some(view) = &mut app.extension {
                draw_extension(frame, column, view, theme, &mut composed.pages);
            }
        }
        Screen::Panel(view) => draw_panel(frame, column, app, theme, view),
        Screen::Menu => draw_menu(frame, column, app, theme),
        Screen::Item => draw_item(frame, column, app, theme, image),
        Screen::Dice => draw_dice(frame, column, app, theme, &mut composed.dice),
        Screen::Combat => draw_combat(frame, column, app, theme),
        Screen::CombatPick(_) => draw_combat_pick(frame, column, app, theme),
        Screen::Page | Screen::End => draw_page(frame, column, body, app, theme, portrait, image),
    }
    if footer_height > 0 {
        draw_footer(frame, footer, app, theme);
    }
}

/// The page of an extension. A picture covers its name when it is ready.
fn draw_extension(
    frame: &mut Frame,
    column: Rect,
    view: &mut ExtensionView,
    theme: &Theme,
    pages: &mut Loader,
) {
    view.draw(frame.buffer_mut(), column, theme, pages.draws_small());
    for (name, area) in view.pictures() {
        let key = format!("{name} {}x{}", area.width, area.height);
        pages.want_copy(&key, name);
        if let Art::Ready(picture) = pages.art(Some(&key)) {
            for position in area.positions() {
                frame.buffer_mut()[position].set_symbol(" ");
            }
            picture.render(frame, *area);
        }
    }
}

/// The prose column: the body width minus the side margins.
fn column(body: Rect) -> Rect {
    let width = body.width.saturating_sub(2 * MARGIN).max(1);
    Rect {
        x: body.x + (body.width - width) / 2,
        y: body.y,
        width,
        height: body.height,
    }
}

fn draw_header(frame: &mut Frame, area: Rect, title: &str, app: &mut App, theme: &Theme) {
    let [row, bar] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    frame.render_widget(
        Paragraph::new(Line::styled(title.to_string(), theme.title)).alignment(Alignment::Center),
        row,
    );
    if bar.height == 0 {
        return;
    }
    let buttons = app.top_buttons();
    let show_bar =
        !app.top_bar.hidden && (!app.top_status.entries.is_empty() || !buttons.is_empty());
    if show_bar {
        let areas = draw_bar(frame, bar, &app.top_status, &buttons, &[], theme);
        app.button_areas.extend(areas);
    } else {
        frame.render_widget(
            Block::new().borders(Borders::TOP).border_style(theme.rule),
            bar,
        );
    }
}

fn draw_footer(frame: &mut Frame, area: Rect, app: &mut App, theme: &Theme) {
    let [rule, bar] = Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(area);
    frame.render_widget(
        Block::new().borders(Borders::TOP).border_style(theme.rule),
        rule,
    );
    if let Some(notice) = &app.notice {
        frame.render_widget(
            Paragraph::new(Line::styled(notice.clone(), theme.note)).style(theme.status),
            bar,
        );
        return;
    }
    let hints: &[&str] = match app.screen {
        Screen::Cover => &["Enter or click to begin · q quit", "Enter · q"],
        Screen::Page => &[
            "1-9 pick · ↑↓ move · Enter choose · q quit",
            "1-9 · ↑↓ · Enter · q",
            "q",
        ],
        Screen::Extension => &[
            "arrows move · Enter select · q quit",
            "arrows · Enter · q",
            "q",
        ],
        Screen::Panel(View::Inventory) if app.extension.is_some() => &[
            "arrows move · Enter select · Backspace back · q quit",
            "arrows · Enter · Backspace · q",
            "Backspace · q",
            "q",
        ],
        Screen::Panel(View::Inventory) => &[
            "↑↓ select · Enter open · PgUp/PgDn page · Backspace back · q quit",
            "↑↓ · Enter · Backspace · q",
            "Backspace · q",
            "q",
        ],
        Screen::Panel(_) => &[
            "PgUp/PgDn page · Backspace back · q quit",
            "Backspace back · q",
            "q",
        ],
        Screen::Menu => &[
            "↑↓ move · Enter choose · Backspace back · q quit",
            "↑↓ · Enter · Backspace · q",
            "q",
        ],
        Screen::Item => &[
            "PgUp/PgDn page · Backspace back · q quit",
            "Backspace back · q",
            "q",
        ],
        Screen::End => &["Enter close", "Enter"],
        Screen::Dice => &["any key or click · q quit", "any key · q", "q"],
        Screen::Combat if app.menu_open() => &[
            "1-9 action · ↑↓ move · Enter choose · q quit",
            "1-9 · ↑↓ · Enter · q",
            "q",
        ],
        Screen::Combat => &["Enter continue · q quit", "Enter · q", "q"],
        Screen::CombatPick(_) => &[
            "↑↓ select · Enter use · Backspace back · q quit",
            "↑↓ · Enter · Backspace · q",
            "Backspace · q",
            "q",
        ],
    };
    let buttons = app.bottom_buttons();
    let areas = draw_bar(frame, bar, &app.bottom_status, &buttons, hints, theme);
    app.button_areas.extend(areas);
}

/// One bar: the values on the left, the first fitting hint, and the
/// fixed-page buttons on the right. Returns the click target of each button.
fn draw_bar(
    frame: &mut Frame,
    area: Rect,
    status: &Status,
    buttons: &[View],
    hints: &[&str],
    theme: &Theme,
) -> Vec<(View, Rect)> {
    let (buttons_line, offsets) = text::buttons_line(buttons, theme);
    let buttons_width = buttons_line.width() as u16;
    if buttons.is_empty() || buttons_width >= area.width {
        let line = text::status_line(status, hints, area.width as usize, theme);
        frame.render_widget(Paragraph::new(line).style(theme.status), area);
        return Vec::new();
    }
    let [left, right] =
        Layout::horizontal([Constraint::Min(0), Constraint::Length(buttons_width)]).areas(area);
    let line = text::status_line(status, hints, left.width as usize, theme);
    frame.render_widget(Paragraph::new(line).style(theme.status), left);
    frame.render_widget(Paragraph::new(buttons_line), right);
    offsets
        .into_iter()
        .map(|(view, x, width)| {
            (
                view,
                Rect {
                    x: right.x + x as u16,
                    y: right.y,
                    width: width as u16,
                    height: 1,
                },
            )
        })
        .collect()
}

fn draw_cover(
    frame: &mut Frame,
    column: Rect,
    app: &App,
    theme: &Theme,
    cover: Option<&mut Picture>,
) {
    let lines = vec![
        Line::styled(app.title.clone(), theme.title).centered(),
        Line::default(),
        Line::styled("Press Enter to begin", theme.hint).centered(),
    ];
    let Some(cover) = cover else {
        // No picture above the title: the title block sits in the middle
        // of the column.
        let y = column.y + column.height.saturating_sub(3) / 2;
        frame.render_widget(
            Paragraph::new(Text::from(lines)),
            Rect {
                x: column.x,
                y,
                width: column.width,
                height: 3,
            },
        );
        return;
    };
    let [picture, caption] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(3)]).areas(column);
    cover.render(frame, picture);
    frame.render_widget(Paragraph::new(Text::from(lines)), caption);
}

/// The dice overlay: one picture per rolled die with the rolled face
/// showing, the total, and the outcome word in its color. The real face
/// photos draw through the terminal's graphics protocol when it has one;
/// dice without photos draw as terminal pixel art, one pixel per half
/// cell, so they stay legible on every terminal, Alacritty included, with
/// no graphics protocol. The scene waits under the overlay and shows when
/// the queue runs empty.
fn draw_dice(frame: &mut Frame, column: Rect, app: &App, theme: &Theme, dice: &mut DiceArt) {
    let Some(check) = app.dice_check() else {
        return;
    };
    let Some(rolled) = &check.dice else {
        return;
    };
    let mut lines = Vec::new();
    lines.push(Line::styled(format!("total {}", rolled.total), theme.check).centered());
    let outcome = check.outcome.replace('_', " ");
    lines.push(Line::styled(outcome, text::outcome_style(&check.outcome, theme)).centered());
    lines.push(
        Line::styled(
            format!("score {} vs {}", check.score, check.target),
            theme.check,
        )
        .centered(),
    );

    let gap: u16 = 1;
    let count = rolled.dice.len() as u16;
    let per_row = (column.width / (dice::DIE_CELLS + gap)).max(1);
    let rows = count.div_ceil(per_row);
    let dice_height = rows * (dice::DIE_ROWS + gap);
    let top = column
        .height
        .saturating_sub(dice_height + lines.len() as u16 + 1)
        / 2;
    let dice_area = Rect {
        y: column.y + top,
        height: dice_height,
        ..column
    };
    for (index, area) in dice::dice_areas(rolled, dice_area).into_iter().enumerate() {
        match dice.image(rolled, index) {
            Some(dice::DieArt::Photo(picture)) => picture.render(frame, area),
            Some(dice::DieArt::Generated(art)) => paint_half_blocks(frame, area, art),
            None => {}
        }
    }
    let text_area = Rect {
        y: dice_area.bottom(),
        height: column.bottom().saturating_sub(dice_area.bottom()),
        ..column
    };
    frame.render_widget(Paragraph::new(Text::from(lines)), text_area);
}

/// A panel: the sheet, the inventory, or the log, paged over the column
/// with the page controls on the last row.
fn draw_panel(frame: &mut Frame, column: Rect, app: &mut App, theme: &Theme, view: View) {
    let columns = column.width as usize;
    let rows = column.height.saturating_sub(1) as usize;
    app.sync_panel(view, columns, rows);
    let selected = app.panel_items.get(app.item_selection).cloned();
    app.item_areas.clear();
    let page: Vec<oink_ui::Line> = app.panel_pager.current().to_vec();
    let lines: Vec<Line<'static>> = page
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let mut styled = text::panel_line(line, theme);
            if line.item.is_some() && line.item == selected {
                styled = styled.style(theme.choice_selected);
            }
            if let Some(id) = &line.item {
                let area = Rect {
                    x: column.x,
                    y: column.y.saturating_add(index as u16),
                    width: column.width,
                    height: 1,
                };
                app.item_areas.push((id.clone(), area));
            }
            styled
        })
        .collect();
    frame.render_widget(Paragraph::new(Text::from(lines)), column);
    let pages = app.panel_pager.pages();
    if pages > 1 {
        let label = format!("< {}/{} >", app.panel_pager.page() + 1, pages);
        let controls = Rect {
            x: column.x,
            y: column.bottom().saturating_sub(1),
            width: column.width,
            height: 1,
        };
        frame.render_widget(
            Paragraph::new(label)
                .style(theme.hint)
                .alignment(Alignment::Right),
            controls,
        );
    }
}

fn draw_map(frame: &mut Frame, column: Rect, app: &mut App, theme: &Theme, art: &mut MapArt) {
    let mut legend = column;
    if let Some(map) = app.map_view().filter(|map| art.can_draw(map)) {
        app.sync_panel(View::Map, column.width as usize, column.height as usize);
        let needed = row_count(app.panel_pager.lines().len()).saturating_add(2);
        let room = column.height.saturating_sub(needed);
        if room >= MIN_MAP_ROWS {
            let drawn = art.draw(
                frame,
                Rect {
                    height: room,
                    ..column
                },
                &map,
            );
            if drawn > 0 {
                let top = drawn + 1;
                legend = Rect {
                    y: column.y + top,
                    height: column.height - top,
                    ..column
                };
            }
        }
    }
    draw_panel(frame, legend, app, theme, View::Map);
}

const MIN_MAP_ROWS: u16 = 6;

/// The save and load menu: one save row and one load row per numbered slot.
///
/// The selected row draws inverted. When a slot is empty, its load row says
/// so. A message above the rows reports the result of the last action.
fn draw_menu(frame: &mut Frame, column: Rect, app: &mut App, theme: &Theme) {
    let width = column.width as usize;
    let mut header = Vec::new();
    if let Some(message) = &app.menu_message {
        for line in wrap::wrap_plain(message, width) {
            header.push(Line::styled(line, theme.note));
        }
        header.push(Line::default());
    }
    let header_height = row_count(header.len()).min(column.height);
    let header_area = Rect {
        height: header_height,
        ..column
    };
    if !header.is_empty() {
        frame.render_widget(Paragraph::new(Text::from(header)), header_area);
    }

    let rows = app.menu_rows();
    let visible = column.height.saturating_sub(header_height) as usize;
    let first = if visible == 0 || app.menu_selection < visible {
        0
    } else {
        app.menu_selection + 1 - visible
    };
    app.menu_areas.clear();
    let first_row = column.y + header_height;
    for ((index, row), y) in rows
        .iter()
        .enumerate()
        .skip(first)
        .take(visible)
        .zip(first_row..)
    {
        if y >= column.bottom() {
            break;
        }
        let area = Rect {
            x: column.x,
            y,
            width: column.width,
            height: 1,
        };
        let style = if index == app.menu_selection {
            theme.choice_selected
        } else {
            theme.choice
        };
        frame.render_widget(Paragraph::new(app.menu_label(*row)).style(style), area);
        app.menu_areas.push((index, area));
    }
}

/// A running fight: the paused scene prose, the two fighter columns, the
/// round log, and the numbered action menu at the bottom. The highlighted
/// action draws inverted, and every row records its click target.
fn draw_combat(frame: &mut Frame, column: Rect, app: &mut App, theme: &Theme) {
    let Some(view) = app.combat.as_ref() else {
        return;
    };
    let width = column.width as usize;
    let action_rows = view.actions.len() as u16 + 1;
    let [prose, status, log, actions] = Layout::vertical([
        Constraint::Min(2),
        Constraint::Length(3),
        Constraint::Min(2),
        Constraint::Length(action_rows),
    ])
    .areas(column);

    // The prose the knot had read before the fight paused it. It scrolls
    // like the page: the offset is clamped to what the area can show, so
    // PgUp, PgDn, and the wheel reach the clipped rows.
    let mut prose_lines: Vec<Line> = Vec::new();
    for paragraph in &view.paragraphs {
        let plain: String = paragraph.iter().map(|run| run.text.as_str()).collect();
        for line in wrap::wrap_plain(&plain, width) {
            prose_lines.push(Line::styled(line, theme.hint));
        }
        prose_lines.push(Line::default());
    }
    let total = prose_lines.len() as u16;
    app.viewport = prose.height;
    app.max_scroll = total.saturating_sub(prose.height);
    app.scroll = app.scroll.min(app.max_scroll);
    frame.render_widget(
        Paragraph::new(Text::from(prose_lines)).scroll((app.scroll, 0)),
        prose,
    );
    if app.max_scroll > 0 {
        let mut state = ScrollbarState::new(total as usize)
            .position(app.scroll as usize)
            .viewport_content_length(prose.height as usize);
        let bar = Rect {
            x: column.right().saturating_sub(1),
            y: prose.y,
            width: 1,
            height: prose.height,
        };
        frame.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight).style(theme.rule),
            bar,
            &mut state,
        );
    }

    // The two columns: the player on the left, the enemy on the right.
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(status);
    frame.render_widget(
        Paragraph::new(Text::from(vec![
            Line::styled(
                format!(
                    "{}{}  {}/{}",
                    theme.marks.fighter(),
                    view.player.name,
                    view.player.hp,
                    view.player.hp_max
                ),
                theme.title,
            ),
            Line::styled(view.player.attack.clone(), theme.check),
        ])),
        left,
    );
    frame.render_widget(
        Paragraph::new(Text::from(vec![
            Line::styled(
                format!(
                    "{}{}  {}/{}",
                    theme.marks.fighter(),
                    view.enemy.name,
                    view.enemy.hp,
                    view.enemy.hp_max
                ),
                theme.title,
            ),
            Line::styled(view.enemy.attack.clone(), theme.check),
        ])),
        right,
    );

    // The lines of the last round, with the tail when they do not fit.
    let mut log_lines: Vec<Line> = Vec::new();
    for line in &view.round {
        for wrapped in wrap::wrap_plain(line, width) {
            log_lines.push(Line::styled(wrapped, theme.note));
        }
    }
    let skip = log_lines.len().saturating_sub(log.height as usize);
    let log_lines = log_lines.split_off(skip.min(log_lines.len()));
    frame.render_widget(Paragraph::new(Text::from(log_lines)), log);

    // The action menu.
    app.combat_areas.clear();
    for ((index, action), y) in view.actions.iter().enumerate().zip(actions.y..) {
        if y >= actions.bottom() {
            break;
        }
        let area = Rect {
            x: column.x,
            y,
            width: column.width,
            height: 1,
        };
        let style = if index == app.selected {
            theme.choice_selected
        } else {
            theme.choice
        };
        frame.render_widget(
            Paragraph::new(format!("{}. {}", index + 1, action.label())).style(style),
            area,
        );
        app.combat_areas.push(area);
    }
}

/// The pick list of a fight: one row per item or spell, with the selected
/// row inverted. Every row records its click target.
fn draw_combat_pick(frame: &mut Frame, column: Rect, app: &mut App, theme: &Theme) {
    let Some(list) = app.combat_pick.as_ref() else {
        return;
    };
    // The app never installs a pick screen with an empty list: an empty
    // inventory or spellbook notices and stays on the action menu.
    app.pick_areas.clear();
    let visible = column.height as usize;
    let first = if app.pick_selection < visible {
        0
    } else {
        app.pick_selection + 1 - visible
    };
    for ((index, entry), y) in list
        .entries
        .iter()
        .enumerate()
        .skip(first)
        .take(visible)
        .zip(column.y..)
    {
        if y >= column.bottom() {
            break;
        }
        let area = Rect {
            x: column.x,
            y,
            width: column.width,
            height: 1,
        };
        let style = if index == app.pick_selection {
            theme.choice_selected
        } else {
            theme.choice
        };
        frame.render_widget(Paragraph::new(entry.name.clone()).style(style), area);
        app.pick_areas.push((entry.id.clone(), area));
    }
}

/// The scene: prose with checks and notices on top, then the choices after
/// one blank row. When the prose does not fit, it scrolls and the choices
/// stay pinned at the bottom. The ending has no choices and closes with the
/// house line.
///
/// The `prose` layout draws text only. The `dialog` layout names the speaker
/// above the prose and draws the portrait column on the tagged side, with the
/// mood text style on the prose. The `image` layout draws the scene picture
/// above the prose, which reads as its description. Without a picture, the
/// `# alt:` text draws as a dim bracketed line instead.
fn draw_page(
    frame: &mut Frame,
    column: Rect,
    body: Rect,
    app: &mut App,
    theme: &Theme,
    portrait: Art,
    image: Art,
) {
    let width = column.width as usize;
    let dialog = app.page.mode == "dialog";
    // A dialog portrait shares the row, so the prose wraps to the narrower
    // text column. Otherwise it takes the whole width. A portrait that is
    // still loading already takes its column, so the prose does not reflow
    // when it lands.
    let has_portrait = !matches!(portrait, Art::Missing);
    let prose_width = if dialog && has_portrait {
        let [_, text] =
            Layout::horizontal([Constraint::Percentage(33), Constraint::Min(1)]).areas(Rect {
                height: 1,
                ..column
            });
        text.width as usize
    } else {
        width
    };
    // The mood variant styles the prose; the records and choices keep their
    // own styles.
    let mut page_theme = *theme;
    page_theme.prose = match app.page.style {
        TextStyle::Bold => theme.prose.add_modifier(Modifier::BOLD),
        TextStyle::Italic => theme.prose.add_modifier(Modifier::ITALIC),
        TextStyle::Dim => theme.prose.add_modifier(Modifier::DIM),
        TextStyle::Normal => theme.prose,
    };
    let (mut lines, mut record_of) = text::page_lines(&app.page, prose_width, &page_theme);
    if dialog {
        if let Some(speaker) = &app.page.speaker {
            lines.insert(0, Line::styled(speaker.clone(), theme.title));
            record_of.insert(0, None);
            lines.insert(1, Line::default());
            record_of.insert(1, None);
        }
    }
    // The alt text takes the picture's place: the scene names its picture
    // when no picture draws, in text mode or when the file failed. A picture
    // that is still decoding keeps its room instead.
    if app.page.mode == "image" && matches!(image, Art::Missing) {
        if let Some(alt) = &app.page.alt {
            let mut alt_lines = vec![Line::default()];
            for line in wrap::wrap_plain(&format!("[ {alt} ]"), width) {
                alt_lines.push(Line::styled(line, theme.hint).centered());
            }
            record_of.splice(0..0, (0..alt_lines.len()).map(|_| None));
            lines.splice(0..0, alt_lines);
        }
    }
    if app.screen == Screen::End {
        lines.push(Line::default());
        record_of.push(None);
        for line in wrap::wrap_plain(THE_END, prose_width) {
            lines.push(Line::styled(line, theme.the_end).centered());
            record_of.push(None);
        }
    }
    let choices: Vec<Vec<Line<'static>>> = app
        .page
        .choices
        .iter()
        .enumerate()
        .map(|(index, runs)| text::choice_lines(index, runs, index == app.selected, width, theme))
        .collect();
    let choice_rows: u16 = choices.iter().map(|lines| row_count(lines.len())).sum();
    let choices_height = if choice_rows == 0 {
        0
    } else {
        (choice_rows + 1).min(column.height.saturating_sub(MIN_PROSE_ROWS))
    };
    let total = row_count(lines.len());
    let available = column.height.saturating_sub(choices_height).max(1);
    // The image layout reserves room for the picture even when the
    // description is short; the other layouts flow the choices under prose.
    let prose_height = if app.page.mode == "image" {
        available
    } else {
        total.clamp(1, available)
    };
    let [prose_area, choices_area, _] = Layout::vertical([
        Constraint::Length(prose_height),
        Constraint::Length(choices_height),
        Constraint::Min(0),
    ])
    .areas(column);

    // A dialog portrait shares the prose area on the tagged side: the
    // picture in one column, the text in the rest. An image-layout picture
    // takes the top of the prose area, above the description.
    let prose_area = if dialog && has_portrait {
        let (picture_area, text_area) = match app.page.side {
            Side::Left => {
                let [picture_area, text_area] =
                    Layout::horizontal([Constraint::Percentage(33), Constraint::Min(1)])
                        .areas(prose_area);
                (picture_area, text_area)
            }
            Side::Right => {
                let [text_area, picture_area] =
                    Layout::horizontal([Constraint::Min(1), Constraint::Percentage(33)])
                        .areas(prose_area);
                (picture_area, text_area)
            }
        };
        if let Art::Ready(picture) = portrait {
            picture.render(frame, picture_area);
        }
        text_area
    } else {
        prose_area
    };
    let text_area = if app.page.mode == "image" {
        split_image(frame, prose_area, image)
    } else {
        prose_area
    };

    app.viewport = text_area.height;
    app.max_scroll = total.saturating_sub(text_area.height);
    app.scroll = app.scroll.min(app.max_scroll);
    frame.render_widget(
        Paragraph::new(Text::from(lines)).scroll((app.scroll, 0)),
        text_area,
    );
    if app.max_scroll > 0 {
        let mut state = ScrollbarState::new(total as usize)
            .position(app.scroll as usize)
            .viewport_content_length(text_area.height as usize);
        let bar = Rect {
            x: body.right().saturating_sub(1),
            y: text_area.y,
            width: 1,
            height: text_area.height,
        };
        frame.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight).style(theme.rule),
            bar,
            &mut state,
        );
    }

    // In debug mode the records take hover targets: the visible rows of
    // each record, clamped to the prose area.
    app.record_areas.clear();
    if app.debug {
        let mut spans: BTreeMap<usize, (u16, u16)> = BTreeMap::new();
        for (line_index, record) in record_of.iter().enumerate() {
            if let Some(record) = record {
                let entry = spans.entry(*record).or_insert((line_index as u16, 0));
                entry.1 += 1;
            }
        }
        let visible_end = app.scroll + text_area.height;
        for (record, (start, count)) in spans {
            let visible_start = start.max(app.scroll);
            let end = start.saturating_add(count).min(visible_end);
            if end <= visible_start {
                continue;
            }
            app.record_areas.push((
                record,
                Rect {
                    x: text_area.x,
                    y: text_area.y + (visible_start - app.scroll),
                    width: text_area.width,
                    height: end - visible_start,
                },
            ));
        }
    }

    app.choice_areas.clear();
    if choices_height != 0 {
        let bottom = choices_area.bottom();
        let mut y = choices_area.y + 1;
        for lines in choices {
            if y >= bottom {
                break;
            }
            let height = row_count(lines.len()).min(bottom - y);
            let area = Rect {
                x: choices_area.x,
                y,
                width: choices_area.width,
                height,
            };
            frame.render_widget(Paragraph::new(Text::from(lines)), area);
            app.choice_areas.push(area);
            y += height;
        }
    }
    // The tooltip sizes against the whole column, not the prose area: a
    // short scene shrinks the prose area to its content, and the empty rows
    // below are exactly where the tooltip belongs.
    draw_hover(frame, app, column, theme);
}

/// The debug tooltip: the raw detail of the hovered record, anchored under
/// its line, above it when the column has no room below, and stretched over
/// the larger of the two sides when the detail does not fit whole.
///
/// The tooltip draws last, so it may cover the choices. That is what a
/// floating overlay does, and it leaves as soon as the pointer moves off
/// the record.
fn draw_hover(frame: &mut Frame, app: &App, column: Rect, theme: &Theme) {
    let Some(detail) = app.hover_detail() else {
        return;
    };
    let Some(&(_, area)) = app
        .record_areas
        .iter()
        .find(|(record, _)| Some(*record) == app.hovered)
    else {
        return;
    };
    let width = area.width.clamp(10, 60);
    let rows: Vec<Line<'static>> = wrap::wrap_plain(&detail, (width - 2) as usize)
        .into_iter()
        .map(|line| Line::styled(line, theme.check))
        .collect();
    if rows.is_empty() {
        return;
    }
    let needed = rows.len() as u16 + 2;
    let below = column.bottom().saturating_sub(area.bottom());
    let above = area.y.saturating_sub(column.y);
    let (y, height) = if below >= needed {
        (area.bottom(), needed)
    } else if above >= needed {
        (area.y.saturating_sub(needed), needed)
    } else if below >= above {
        (area.bottom(), below.max(1))
    } else {
        (column.y, above.max(1))
    };
    let tooltip = Rect {
        x: area.x,
        y,
        width,
        height,
    };
    frame.render_widget(Clear, tooltip);
    frame.render_widget(
        Paragraph::new(Text::from(rows))
            .block(Block::new().borders(Borders::ALL).border_style(theme.rule)),
        tooltip,
    );
}

/// The detail page of one inventory item. The picture, when the rulebook
/// gives one, takes the top of the page with the text below. Page controls
/// sit on the last row, as in the panels.
fn draw_item(frame: &mut Frame, column: Rect, app: &mut App, theme: &Theme, image: Art) {
    let text_area = split_image(frame, column, image);
    let rows = text_area.height.saturating_sub(1) as usize;
    app.sync_item(text_area.width as usize, rows);
    let lines: Vec<Line<'static>> = app
        .item_pager
        .current()
        .iter()
        .map(|line| text::panel_line(line, theme))
        .collect();
    frame.render_widget(Paragraph::new(Text::from(lines)), text_area);
    let pages = app.item_pager.pages();
    if pages > 1 {
        let label = format!("< {}/{} >", app.item_pager.page() + 1, pages);
        let controls = Rect {
            x: text_area.x,
            y: text_area.bottom().saturating_sub(1),
            width: text_area.width,
            height: 1,
        };
        frame.render_widget(
            Paragraph::new(label)
                .style(theme.hint)
                .alignment(Alignment::Right),
            controls,
        );
    }
}

/// Draw a scene or item picture at the top of `area` and return the text
/// area below it. A picture that is still loading keeps its rows, so the
/// text does not jump when it lands. A small area keeps all the rows for
/// the text.
fn split_image(frame: &mut Frame, area: Rect, image: Art) -> Rect {
    if matches!(image, Art::Missing) || area.height < 8 {
        return area;
    }
    let height = (area.height * 2 / 5).clamp(3, 14);
    let [picture_area, text_area] =
        Layout::vertical([Constraint::Length(height), Constraint::Min(1)]).areas(area);
    if let Art::Ready(picture) = image {
        picture.render(frame, picture_area);
    }
    text_area
}

fn row_count(count: usize) -> u16 {
    u16::try_from(count).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::tests::{app, app_debug};
    use crate::tui::app::{Action, Record};
    use oink_core::markup;
    use oink_ui::reader::{NoticeKind, NoticeSubject, ReaderNotice};
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Position;
    use ratatui::style::Modifier;
    use ratatui::Terminal;

    fn render(app: &mut App, width: u16, height: u16) -> Buffer {
        render_with(app, width, height, Art::Missing, Art::Missing)
    }

    fn render_with(app: &mut App, width: u16, height: u16, portrait: Art, image: Art) -> Buffer {
        let painter = crate::picture::Painter::halfblocks();
        let mut composed = ComposedArt::new(std::path::Path::new("."), &painter);
        render_composed(app, width, height, portrait, image, &mut composed)
    }

    fn render_composed(
        app: &mut App,
        width: u16,
        height: u16,
        portrait: Art,
        image: Art,
        composed: &mut ComposedArt,
    ) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let theme = Theme::colored();
        terminal
            .draw(|frame| draw(frame, app, &theme, None, portrait, image, composed))
            .unwrap();
        terminal.backend().buffer().clone()
    }

    fn picture() -> Picture {
        use image::GenericImage;
        // A vertical gradient so the half-block fallback paints visible
        // upper/lower blocks rather than a flat fill.
        let mut image = image::DynamicImage::new_rgb8(4, 4);
        for y in 0..4 {
            for x in 0..4 {
                let value = if y < 2 { 255 } else { 0 };
                image.put_pixel(x, y, image::Rgba([value, value, value, 255]));
            }
        }
        crate::picture::Painter::halfblocks().view(image)
    }

    fn row(buffer: &Buffer, y: u16) -> String {
        (0..buffer.area.width)
            .map(|x| buffer.cell((x, y)).unwrap().symbol())
            .collect::<String>()
            .trim_end()
            .to_string()
    }

    fn lines_of(buffer: &Buffer) -> Vec<String> {
        (0..buffer.area.height).map(|y| row(buffer, y)).collect()
    }

    #[test]
    fn a_page_shows_title_prose_choices_and_status() {
        let mut app = app();
        let buffer = render(&mut app, 60, 16);
        let rows = lines_of(&buffer);
        assert_eq!(rows[0].trim(), "Têst");
        assert!(rows[1].starts_with("────"), "{rows:?}");
        assert_eq!(rows[2].trim(), "A door, and a long corridor behind it.");
        assert_eq!(rows[3].trim(), "", "one blank row before the choices");
        let first = rows
            .iter()
            .position(|r| r.trim() == "1. Open the door")
            .unwrap();
        assert_eq!(first, 4, "short scenes flow the choices under the prose");
        assert_eq!(rows[first + 1].trim(), "2. Leave");
        assert_eq!(app.choice_areas.len(), 2);
        assert_eq!(app.choice_areas[0].y, first as u16);
        assert_eq!(app.choice_areas[1].y, first as u16 + 1);
        assert!(rows[14].starts_with("────"), "{rows:?}");
        assert!(rows[15].contains("Health 10/10"), "{rows:?}");
        assert!(
            rows[15].contains("Sheet"),
            "the bottom bar shows buttons: {rows:?}"
        );
        assert!(rows[15].contains("Menu"), "{rows:?}");
        assert!(
            !app.button_areas.is_empty(),
            "the buttons record click targets"
        );

        let x = app.choice_areas[0].x;
        let selected = buffer.cell((x, first as u16)).unwrap();
        assert!(selected.modifier.contains(Modifier::REVERSED));
        let other = buffer.cell((x, first as u16 + 1)).unwrap();
        assert!(!other.modifier.contains(Modifier::REVERSED));
    }

    #[test]
    fn the_prose_column_uses_the_terminal_width() {
        for width in [40u16, 80, 120, 160] {
            let mut app = app();
            let buffer = render(&mut app, width, 16);
            let rows = lines_of(&buffer);
            let leading = rows[2].len() - rows[2].trim_start().len();
            assert_eq!(leading, MARGIN as usize, "the margin holds at {width}");
            assert_eq!(
                app.choice_areas[0].width,
                width - 2 * MARGIN,
                "the column fills the width at {width}"
            );
        }
    }

    #[test]
    fn a_hidden_top_bar_gives_its_row_back() {
        let mut visible = app();
        let buffer = render(&mut visible, 40, 12);
        let rows = lines_of(&buffer);
        assert!(rows[2].contains("A door"), "{rows:?}");

        let mut hidden = app();
        hidden.top_bar.hidden = true;
        let buffer = render(&mut hidden, 40, 12);
        let rows = lines_of(&buffer);
        assert!(
            rows[1].contains("A door"),
            "the hidden bar frees its row: {rows:?}"
        );
    }

    #[test]
    fn long_prose_scrolls_and_keeps_the_choices_visible() {
        let mut app = app();
        app.page.paragraphs = (0..12)
            .map(|n| markup::parse(&format!("Paragraph {n}.")))
            .collect();
        let buffer = render(&mut app, 40, 12);
        assert!(app.max_scroll > 0, "{}", app.max_scroll);
        let rows = lines_of(&buffer);
        assert!(
            rows.iter().any(|r| r.trim() == "1. Open the door"),
            "{rows:?}"
        );
        assert!(rows[2].contains("Paragraph 0."), "{rows:?}");

        app.update(Action::ScrollBottom).unwrap();
        let buffer = render(&mut app, 40, 12);
        let rows = lines_of(&buffer);
        assert!(!rows[2].contains("Paragraph 0."), "{rows:?}");
        assert!(rows.iter().any(|r| r.contains("Paragraph 11.")), "{rows:?}");
    }

    #[test]
    fn long_combat_prose_scrolls_and_keeps_the_menu_pinned() {
        use crate::tui::app::CombatView;
        use oink_core::{CombatAction, Combatant};

        let mut app = app();
        app.screen = Screen::Combat;
        app.combat = Some(CombatView {
            paragraphs: (0..12)
                .map(|n| markup::parse(&format!("Charge {n}.")))
                .collect(),
            player: Combatant {
                name: "You".to_string(),
                hp: 12,
                hp_max: 12,
                attack: "Might +5".to_string(),
            },
            enemy: Combatant {
                name: "Orc".to_string(),
                hp: 6,
                hp_max: 6,
                attack: "Might +2".to_string(),
            },
            round: vec!["You miss the Orc.".to_string()],
            actions: vec![
                CombatAction::Attack,
                CombatAction::UseItem,
                CombatAction::Special,
            ],
        });
        let buffer = render(&mut app, 40, 20);
        assert!(app.max_scroll > 0, "the clipped prose can scroll");
        let rows = lines_of(&buffer);
        assert!(rows[2].contains("Charge 0."), "{rows:?}");
        assert!(
            rows.iter().any(|r| r.contains("1. attack")),
            "the menu stays on screen: {rows:?}"
        );

        // The clipped rows become reachable: the bottom of the prose
        // shows, and the action menu stays pinned under it.
        app.update(Action::ScrollBottom).unwrap();
        let buffer = render(&mut app, 40, 20);
        let rows = lines_of(&buffer);
        assert!(!rows[2].contains("Charge 0."), "{rows:?}");
        assert!(
            rows.iter().any(|r| r.contains("Charge 11.")),
            "the last paragraph is reachable: {rows:?}"
        );
        assert!(
            rows.iter().any(|r| r.contains("1. attack")),
            "the menu stays pinned: {rows:?}"
        );
    }

    #[test]
    fn an_oversized_word_expands_scrolling_and_choice_rows() {
        let mut app = app();
        app.page.paragraphs = vec![markup::parse(&"x".repeat(200))];
        app.page.choices = vec![markup::parse(&"y".repeat(50)), markup::parse("ok")];
        let buffer = render(&mut app, 40, 12);
        assert_eq!(app.max_scroll, 2, "the split word counts toward scrolling");
        assert_eq!(app.choice_areas[0].height, 2, "the split choice wraps");
        assert_eq!(app.choice_areas[1].height, 1);
        let rows = lines_of(&buffer);
        assert!(rows[2].contains("xxxx"), "{rows:?}");
        assert!(rows.iter().any(|r| r.contains("yyyy")), "{rows:?}");
    }

    #[test]
    fn an_empty_log_shows_the_notice_and_no_controls() {
        let mut app = app();
        app.update(Action::Open(View::Log)).unwrap();
        let buffer = render(&mut app, 40, 12);
        let rows = lines_of(&buffer);
        assert_eq!(rows[0].trim(), "Log");
        assert!(
            rows.iter().any(|r| r.contains("No entries yet.")),
            "{rows:?}"
        );
        assert!(
            !rows.iter().any(|r| r.contains("< 1/")),
            "one page needs no controls: {rows:?}"
        );
    }

    #[test]
    fn a_panel_shows_its_title_lines_and_page_controls() {
        let mut app = app();
        for number in 0..20 {
            app.log.push(format!("entry {number}"));
        }
        app.update(Action::Open(View::Log)).unwrap();
        let buffer = render(&mut app, 40, 12);
        let rows = lines_of(&buffer);
        assert_eq!(rows[0].trim(), "Log");
        assert!(rows[2].contains("entry 19"), "{rows:?}");
        assert!(rows[8].contains("entry 13"), "{rows:?}");
        assert!(rows[9].ends_with("< 1/3 >"), "{rows:?}");
        assert!(
            rows[11].contains("Sheet"),
            "the bottom bar keeps its buttons: {rows:?}"
        );

        app.update(Action::PageDown).unwrap();
        let buffer = render(&mut app, 40, 12);
        let rows = lines_of(&buffer);
        assert!(rows[2].contains("entry 12"), "{rows:?}");
        assert!(rows[9].ends_with("< 2/3 >"), "{rows:?}");
    }

    #[test]
    fn a_dialog_scene_names_the_speaker() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        let buffer = render(&mut app, 40, 12);
        let rows = lines_of(&buffer);
        assert!(
            rows.iter().any(|r| r.trim().starts_with("keeper")),
            "{rows:?}"
        );
        assert!(
            rows.iter().any(|r| r.trim().starts_with("Inside.")),
            "{rows:?}"
        );
        assert!(rows.iter().any(|r| r.contains("1. Sit")), "{rows:?}");
    }

    #[test]
    fn an_image_layout_draws_the_picture_above_the_description() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.page.mode, "image");
        let mut image = picture();
        let buffer = render_with(&mut app, 40, 16, Art::Missing, Art::Ready(&mut image));
        let rows = lines_of(&buffer);
        assert!(
            rows.iter().any(|r| r.contains("Two ways down.")),
            "{rows:?}"
        );
        assert!(
            rows.iter().any(|r| r.contains("1. The bridge")),
            "the choices draw without a map marker: {rows:?}"
        );
        let drawn: String = buffer.content().iter().map(|cell| cell.symbol()).collect();
        assert!(
            drawn.contains('▀') || drawn.contains('▄'),
            "the picture draws half blocks"
        );
    }

    #[test]
    fn an_image_scene_without_a_picture_shows_the_alt_text() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.page.mode, "image");
        // Text mode, or an unreadable picture file: no picture draws, and
        // the alt text takes its place as a dim bracketed line.
        let buffer = render_with(&mut app, 40, 16, Art::Missing, Art::Missing);
        let rows = lines_of(&buffer);
        assert!(
            rows.iter()
                .any(|r| r.contains("[ the valley under fresh snow ]")),
            "{rows:?}"
        );
    }

    #[test]
    fn a_scene_without_the_alt_tag_draws_no_marker() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        app.update(Action::Confirm).unwrap();
        app.page.alt = None;
        let buffer = render_with(&mut app, 40, 16, Art::Missing, Art::Missing);
        let rows = lines_of(&buffer);
        assert!(
            rows.iter().all(|r| !r.contains('[')),
            "no bracketed marker without the tag: {rows:?}"
        );
    }

    #[test]
    fn a_drawn_picture_leaves_the_alt_text_out() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        app.update(Action::Confirm).unwrap();
        let mut image = picture();
        let buffer = render_with(&mut app, 40, 16, Art::Missing, Art::Ready(&mut image));
        let rows = lines_of(&buffer);
        assert!(
            rows.iter().all(|r| !r.contains("valley under")),
            "the alt text stays out while the picture draws: {rows:?}"
        );
    }

    #[test]
    fn a_picture_still_loading_keeps_the_alt_text_out() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.page.mode, "image");
        // The picture decodes on a worker thread: its rows stay reserved and
        // the alt text stays out, so the page does not flicker when the
        // picture lands.
        let buffer = render_with(&mut app, 40, 16, Art::Missing, Art::Loading);
        let rows = lines_of(&buffer);
        assert!(
            rows.iter().all(|r| !r.contains("valley under")),
            "the alt text waits while the picture loads: {rows:?}"
        );
        assert!(
            rows.iter().any(|r| r.contains("Two ways down.")),
            "the description draws under the reserved rows: {rows:?}"
        );
    }

    #[test]
    fn a_portrait_still_loading_already_wraps_the_prose() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        app.page.paragraphs = vec![markup::parse("AAAAAAAAAA BBBBBBBBBB CCCCCCCCCC DDDDDDDDDD")];
        // The prose wraps to the portrait column before the picture lands,
        // so the text does not reflow when it does.
        let buffer = render_with(&mut app, 40, 16, Art::Loading, Art::Missing);
        let rows = lines_of(&buffer);
        let line = rows
            .iter()
            .find(|row| row.contains("AAAAAAAAAA"))
            .expect("the prose draws");
        assert!(line.contains("BBBBBBBBBB"), "{line:?}");
        assert!(!line.contains("CCCC"), "{line:?}");
    }

    #[test]
    fn a_dialog_portrait_draws_on_the_tagged_side() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.page.mode, "dialog");
        assert_eq!(app.page.side, Side::Right);
        let mut portrait = picture();
        let buffer = render_with(&mut app, 40, 16, Art::Ready(&mut portrait), Art::Missing);
        let rows = lines_of(&buffer);
        let prose = rows
            .iter()
            .find(|r| r.contains("Inside."))
            .expect("the prose draws");
        let leading = prose.len() - prose.trim_start().len();
        assert!(
            leading < 10,
            "a right-side portrait leaves the prose on the left: {prose:?}"
        );
        let drawn: String = buffer.content().iter().map(|cell| cell.symbol()).collect();
        assert!(drawn.contains('▀') || drawn.contains('▄'));
    }

    #[test]
    fn a_dialog_portrait_wraps_the_prose_to_its_column() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        assert_eq!(app.page.mode, "dialog");
        // Words that fit the narrow text column stay on the line, and the
        // next word wraps instead of running under the portrait.
        app.page.paragraphs = vec![markup::parse("AAAAAAAAAA BBBBBBBBBB CCCCCCCCCC DDDDDDDDDD")];
        let mut portrait = picture();
        let buffer = render_with(&mut app, 40, 16, Art::Ready(&mut portrait), Art::Missing);
        let rows = lines_of(&buffer);
        let line = rows
            .iter()
            .find(|row| row.contains("AAAAAAAAAA"))
            .expect("the prose draws");
        assert!(
            line.contains("BBBBBBBBBB"),
            "the second word fits the text column: {line:?}"
        );
        assert!(
            !line.contains("CCCC"),
            "the next word wraps instead of reaching the portrait column: {line:?}"
        );
    }

    #[test]
    fn a_prose_layout_draws_no_scene_picture() {
        let mut app = app();
        assert_eq!(app.page.mode, "prose");
        // Even with a picture offered, the prose layout draws text only.
        let mut image = picture();
        let buffer = render_with(&mut app, 40, 16, Art::Missing, Art::Ready(&mut image));
        let drawn: String = buffer.content().iter().map(|cell| cell.symbol()).collect();
        assert!(
            !drawn.contains('▀') && !drawn.contains('▄'),
            "the prose layout draws no picture"
        );
    }

    #[test]
    fn the_dice_overlay_draws_pictures_and_the_outcome() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        let check = app.dice_check().unwrap().clone();
        let rolled = check.dice.clone().expect("the check rolled dice");
        let buffer = render(&mut app, 40, 16);
        let rows = lines_of(&buffer);
        assert_eq!(rows[0].trim(), "might check", "{rows:?}");
        assert!(
            rows.iter()
                .any(|row| row.contains('▀') || row.contains('▄')),
            "the dice draw as half-block pictures: {rows:?}"
        );
        assert!(
            rows.iter()
                .any(|row| row.contains(&format!("total {}", rolled.total))),
            "{rows:?}"
        );
        let outcome = check.outcome.replace('_', " ");
        assert!(rows.iter().any(|row| row.trim() == outcome), "{rows:?}");
    }

    #[test]
    fn text_mode_keeps_the_generated_dice_art() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        let check = app.dice_check().unwrap().clone();
        let rolled = check.dice.clone().expect("the check rolled dice");
        let mut terminal = Terminal::new(TestBackend::new(40, 16)).unwrap();
        let theme = Theme::colored();
        let painter = crate::picture::Painter::probe(crate::picture::Images::Text);
        let mut composed = ComposedArt::new(std::path::Path::new("."), &painter);
        terminal
            .draw(|frame| {
                draw(
                    frame,
                    &mut app,
                    &theme,
                    None,
                    Art::Missing,
                    Art::Missing,
                    &mut composed,
                )
            })
            .unwrap();
        let buffer = terminal.backend().buffer().clone();
        let rows = lines_of(&buffer);
        assert!(
            rows.iter()
                .any(|row| row.contains('▀') || row.contains('▄')),
            "the generated art draws without a graphics protocol: {rows:?}"
        );
        assert!(
            rows.iter()
                .any(|row| row.contains(&format!("total {}", rolled.total))),
            "{rows:?}"
        );
    }

    #[test]
    fn the_ending_shows_the_prose_and_the_house_line() {
        let mut app = app();
        app.update(Action::Pick(1)).unwrap();
        assert_eq!(
            app.screen,
            Screen::End,
            "a check without the dice tag opens no overlay"
        );
        let buffer = render(&mut app, 40, 12);
        let rows = lines_of(&buffer);
        assert!(rows.iter().any(|r| r.contains("You leave.")), "{rows:?}");
        assert!(
            rows.iter().all(|r| !r.contains("⚄ might check")),
            "an untagged active check draws no line by default: {rows:?}"
        );
        let width = (40 - 2 * MARGIN) as usize;
        let ending = wrap::wrap_plain(THE_END, width);
        assert!(ending.len() > 1, "the house line wraps at this width");
        for line in ending {
            assert!(
                rows.iter().any(|r| r.trim() == line),
                "{line:?} missing from {rows:?}"
            );
        }
        assert!(app.choice_areas.is_empty());
        assert!(
            rows[11].contains("Menu"),
            "the ending keeps the bar buttons: {rows:?}"
        );
    }

    #[test]
    fn a_notice_replaces_the_status_bar() {
        let mut app = app();
        app.notice = Some("warning: cannot read art/cover.png".to_string());
        let buffer = render(&mut app, 60, 16);
        assert!(
            row(&buffer, 15).contains("warning: cannot read art/cover.png"),
            "{:?}",
            row(&buffer, 15)
        );
    }

    #[test]
    fn a_debug_hover_draws_the_tooltip_near_the_record() {
        let mut app = app_debug();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        let _first_frame = render(&mut app, 60, 20);
        assert!(
            !app.record_areas.is_empty(),
            "the records take hover targets"
        );
        let (_, area) = app.record_areas[0];
        app.update(Action::Hover(Position::new(area.x + 1, area.y)))
            .unwrap();
        let buffer = render(&mut app, 60, 20);
        let rows = lines_of(&buffer);
        assert!(
            rows.iter().any(|r| r.contains("might sense")),
            "the tooltip shows the calculation: {rows:?}"
        );

        // Without debug the hover draws nothing.
        let mut quiet = crate::tui::app::tests::app();
        quiet.update(Action::Pick(0)).unwrap();
        quiet.update(Action::Hover(Position::new(3, 3))).unwrap();
        let buffer = render(&mut quiet, 60, 20);
        let rows = lines_of(&buffer);
        assert!(rows.iter().all(|r| !r.contains("might sense")));
    }

    #[test]
    fn a_tooltip_on_a_page_of_one_notice_gets_its_room() {
        let mut app = app_debug();
        // A scene with one notice and no prose: the prose area shrinks to
        // one row, and the tooltip must still show its whole detail.
        app.page.paragraphs.clear();
        app.page.choices.clear();
        app.page.records = vec![Record::Notice {
            notice: ReaderNotice {
                kind: NoticeKind::Gain,
                subject: NoticeSubject::Item,
                text: "Added to inventory: Brass Key".to_string(),
            },
            detail: "item added: key".to_string(),
        }];
        app.hovered = Some(0);
        let buffer = render(&mut app, 60, 20);
        let rows = lines_of(&buffer);
        assert!(
            rows.iter().any(|r| r.contains("item added: key")),
            "the tooltip draws its text below the one-row scene: {rows:?}"
        );
    }

    #[test]
    fn a_tiny_window_shows_a_hint_instead_of_panicking() {
        let mut app = app();
        render(&mut app, 60, 16);
        assert_eq!(app.choice_areas.len(), 2, "the big window records choices");
        app.menu_areas = vec![(0, Rect::new(0, 2, 40, 1))];
        app.item_areas = vec![("key".to_string(), Rect::new(0, 3, 40, 1))];
        app.button_areas = vec![(View::Map, Rect::new(0, 4, 10, 1))];
        let buffer = render(&mut app, 60, 5);
        assert!(row(&buffer, 0).contains("Window too small"));
        assert!(
            app.choice_areas.is_empty(),
            "stale choice targets must not survive the resize"
        );
        assert!(
            app.menu_areas.is_empty(),
            "stale menu targets must not survive the resize"
        );
        assert!(
            app.item_areas.is_empty(),
            "stale item targets must not survive the resize"
        );
        assert!(
            app.button_areas.is_empty(),
            "stale button targets must not survive the resize"
        );
    }

    fn ravine() -> (App, std::path::PathBuf) {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/high-pass");
        let bundle = oink_bundle::Bundle::open(&dir).expect("the demo opens");
        let engine = oink_bundle::game::load(&bundle, Some(7)).expect("the demo loads");
        let ui = oink_ui::UiConfig::from_config(&bundle.config).expect("the ui block parses");
        let presentation = crate::tui::app::Presentation {
            top_bar: ui.top_bar,
            bottom_bar: ui.bottom_bar,
            characters: ui.characters,
            maps: ui.maps,
            marks: crate::tui::theme::Marks::Unicode,
        };
        let saves = crate::saves::Saves::new(std::env::temp_dir().join("oink-map-view-saves"), 3);
        let mut app = App::new(engine, false, presentation, saves, false).unwrap();
        for _ in 0..40 {
            let here = app
                .map_view()
                .and_then(|map| map.here)
                .map(|spot| spot.label);
            if here.as_deref() == Some("Warning cairn") {
                app.update(Action::Open(View::Map)).unwrap();
                return (app, dir);
            }
            match app.screen {
                Screen::Page => app.update(Action::Pick(0)).unwrap(),
                _ => app.update(Action::Confirm).unwrap(),
            }
        }
        panic!("the demo never reached the ravine");
    }

    fn legend_row(rows: &[String], text: &str) -> usize {
        rows.iter()
            .position(|row| row.trim() == text)
            .unwrap_or_else(|| panic!("no `{text}` row: {rows:?}"))
    }

    #[test]
    fn in_text_mode_the_map_page_shows_the_numbered_legend_alone() {
        let (mut app, dir) = ravine();
        let painter = crate::picture::Painter::probe(crate::picture::Images::Text);
        let mut composed = ComposedArt::new(&dir, &painter);
        let buffer = render_composed(&mut app, 60, 24, Art::Missing, Art::Missing, &mut composed);
        let rows = lines_of(&buffer);
        assert!(
            rows.iter().any(|row| row.contains("The Ravine")),
            "{rows:?}"
        );
        let here = legend_row(&rows, "◉ You are here: Warning cairn");
        assert_eq!(legend_row(&rows, "1  The shrine"), here + 1);
        assert!(
            rows.iter()
                .all(|row| !row.contains('▀') && !row.contains('◆')),
            "no picture and no choices as locations: {rows:?}"
        );
        let x = rows[here]
            .find('◉')
            .map(|byte| rows[here][..byte].chars().count());
        let cell = buffer.cell((x.unwrap() as u16, here as u16)).unwrap();
        assert!(cell.modifier.contains(Modifier::BOLD), "the mark is bold");
    }

    #[test]
    fn with_half_blocks_the_map_page_draws_the_marked_map_above_the_legend() {
        let (mut app, dir) = ravine();
        let mut composed = ComposedArt::new(&dir, &crate::picture::Painter::halfblocks());
        let buffer = render_composed(&mut app, 60, 30, Art::Missing, Art::Missing, &mut composed);
        let rows = lines_of(&buffer);
        let here = legend_row(&rows, "◉ You are here: Warning cairn");
        assert_eq!(legend_row(&rows, "1  The shrine"), here + 1);
        let picture: Vec<usize> = (0..rows.len())
            .filter(|row| rows[*row].contains('▀'))
            .collect();
        assert!(picture.len() > 6, "the map draws: {rows:?}");
        assert!(
            picture.iter().all(|row| *row < here),
            "the legend sits under the map"
        );
        let black =
            (0..buffer.area.width).flat_map(|x| picture.iter().map(move |y| (x, *y as u16)));
        let inked = black
            .filter_map(|position| buffer.cell(position))
            .any(|cell| cell.fg == ratatui::style::Color::Rgb(0, 0, 0));
        assert!(inked, "the markers are drawn in ink");
    }
}

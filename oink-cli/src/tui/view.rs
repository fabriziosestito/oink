//! Drawing: a header with the title, the page column, and a footer with the
//! status bar. The view also records where the choices landed and how far
//! the prose can scroll, so the state can answer clicks and keys.

use oink_ui::View;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::text::{Line, Text};
use ratatui::widgets::{
    Block, Borders, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
};
use ratatui::Frame;

use crate::game::THE_END;
use crate::picture::Picture;
use crate::wrap;

use super::app::{App, Screen};
use super::dice::{self, DiceArt};
use super::text;
use super::theme::Theme;

/// The widest prose column, in cells.
pub const MEASURE: u16 = 80;
/// Cells kept free on each side of the column.
const MARGIN: u16 = 2;
/// Rows kept for the prose when the choices are tall.
const MIN_PROSE_ROWS: u16 = 3;

pub fn draw(
    frame: &mut Frame,
    app: &mut App,
    theme: &Theme,
    cover: Option<&mut Picture>,
    portrait: Option<&mut Picture>,
    image: Option<&mut Picture>,
    dice: &mut DiceArt,
) {
    let area = frame.area();
    if area.height < 6 || area.width < 2 * MARGIN + 4 {
        // No row was drawn, so every hit target from the previous frame is
        // stale. Clear them all, or a click where a menu row or inventory
        // item used to be still activates it.
        app.choice_areas.clear();
        app.menu_areas.clear();
        app.item_areas.clear();
        frame.render_widget(Paragraph::new("Window too small").style(theme.hint), area);
        return;
    }
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(1),
        Constraint::Length(2),
    ])
    .areas(area);
    let title = match app.screen {
        Screen::Cover => String::new(),
        Screen::Panel(View::Sheet) => "Sheet".to_string(),
        Screen::Panel(View::Inventory) => "Inventory".to_string(),
        Screen::Panel(View::Log) => "Log".to_string(),
        Screen::Panel(_) => String::new(),
        Screen::Menu => "Menu".to_string(),
        Screen::Item => app.detail_title(),
        Screen::Dice => app
            .dice_check()
            .map(|check| format!("{} check", check.ability))
            .unwrap_or_default(),
        Screen::Page | Screen::End => app.title.clone(),
    };
    draw_header(frame, header, &title, theme);
    let column = column(body);
    match app.screen {
        Screen::Cover => draw_cover(frame, column, app, theme, cover),
        Screen::Panel(view) => draw_panel(frame, column, app, theme, view),
        Screen::Menu => draw_menu(frame, column, app, theme),
        Screen::Item => draw_item(frame, column, app, theme, image),
        Screen::Dice => draw_dice(frame, column, app, theme, dice),
        Screen::Page | Screen::End => draw_page(frame, column, body, app, theme, portrait, image),
    }
    draw_footer(frame, footer, app, theme);
}

/// The prose column: at most `MEASURE` wide, centered.
fn column(body: Rect) -> Rect {
    let width = body.width.saturating_sub(2 * MARGIN).clamp(1, MEASURE);
    Rect {
        x: body.x + (body.width - width) / 2,
        y: body.y,
        width,
        height: body.height,
    }
}

fn draw_header(frame: &mut Frame, area: Rect, title: &str, theme: &Theme) {
    let [row, rule] = Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(area);
    frame.render_widget(
        Paragraph::new(Line::styled(title.to_string(), theme.title)).alignment(Alignment::Center),
        row,
    );
    frame.render_widget(
        Block::new().borders(Borders::TOP).border_style(theme.rule),
        rule,
    );
}

fn draw_footer(frame: &mut Frame, area: Rect, app: &App, theme: &Theme) {
    let [rule, bar] = Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(area);
    frame.render_widget(
        Block::new().borders(Borders::TOP).border_style(theme.rule),
        rule,
    );
    let hints: &[&str] = match app.screen {
        Screen::Cover => &["Enter or click to begin · q quit", "Enter · q"],
        Screen::Page => &[
            "1-9 pick · ↑↓ move · Enter choose · q quit",
            "1-9 · ↑↓ · Enter · q",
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
    };
    let line = match &app.notice {
        Some(notice) => Line::styled(notice.clone(), theme.note),
        None => text::status_line(&app.status, hints, bar.width as usize, theme),
    };
    frame.render_widget(Paragraph::new(line).style(theme.status), bar);
}

fn draw_cover(
    frame: &mut Frame,
    column: Rect,
    app: &App,
    theme: &Theme,
    cover: Option<&mut Picture>,
) {
    let [picture, caption] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(3)]).areas(column);
    if let Some(cover) = cover {
        cover.render(frame, picture);
    }
    let lines = vec![
        Line::styled(app.title.clone(), theme.title).centered(),
        Line::default(),
        Line::styled("Press Enter to begin", theme.hint).centered(),
    ];
    frame.render_widget(Paragraph::new(Text::from(lines)), caption);
}

/// The dice overlay: one generated picture per rolled die with the rolled
/// number stamped in, the total, and the outcome word in its color. Each
/// picture is terminal pixel art: the art is exactly the size of its cells,
/// one pixel per half cell, so it stays legible on every terminal, Alacritty
/// included, with no graphics protocol. The scene waits under the overlay
/// and shows when the queue runs empty.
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
        if let Some(art) = dice.image(rolled, index) {
            dice::paint(frame, area, art);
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

/// The scene: prose with checks and notices on top, then the choices after
/// one blank row. When the prose does not fit, it scrolls and the choices
/// stay pinned at the bottom. The ending has no choices and closes with the
/// house line.
///
/// A dialog scene names the speaker above the prose and draws the portrait
/// of the speaker on the left, when the player loaded one. A map scene
/// draws the map label above the choices and marks each choice as a
/// location.
fn draw_page(
    frame: &mut Frame,
    column: Rect,
    body: Rect,
    app: &mut App,
    theme: &Theme,
    portrait: Option<&mut Picture>,
    image: Option<&mut Picture>,
) {
    let width = column.width as usize;
    let mut lines = text::page_lines(&app.page, width, theme);
    let dialog = app.page.mode == "dialog";
    let map = app.page.mode == "map";
    if dialog {
        if let Some(speaker) = &app.page.speaker {
            lines.insert(0, Line::styled(speaker.clone(), theme.title));
            lines.insert(1, Line::default());
        }
    }
    if map {
        if let Some(label) = &app.page.map {
            lines.push(Line::default());
            lines.push(Line::styled(label.clone(), theme.title));
        }
    }
    if app.screen == Screen::End {
        lines.push(Line::default());
        for line in wrap::wrap_plain(THE_END, width) {
            lines.push(Line::styled(line, theme.the_end).centered());
        }
    }
    let choices: Vec<Vec<Line<'static>>> = app
        .page
        .choices
        .iter()
        .enumerate()
        .map(|(index, runs)| {
            text::choice_lines(index, runs, index == app.selected, map, width, theme)
        })
        .collect();
    let choice_rows: u16 = choices.iter().map(|lines| row_count(lines.len())).sum();
    let choices_height = if choice_rows == 0 {
        0
    } else {
        (choice_rows + 1).min(column.height.saturating_sub(MIN_PROSE_ROWS))
    };
    let total = row_count(lines.len());
    let prose_height = total.clamp(1, column.height.saturating_sub(choices_height).max(1));
    let [prose_area, choices_area, _] = Layout::vertical([
        Constraint::Length(prose_height),
        Constraint::Length(choices_height),
        Constraint::Min(0),
    ])
    .areas(column);

    // A dialog portrait shares the prose area: the picture on the left,
    // the text on the rest. A scene picture takes the top of the prose
    // area, above the text.
    let prose_area = if let Some(picture) = portrait {
        let [picture_area, text_area] =
            Layout::horizontal([Constraint::Percentage(33), Constraint::Min(1)]).areas(prose_area);
        picture.render(frame, picture_area);
        text_area
    } else {
        prose_area
    };
    let text_area = split_image(frame, prose_area, image);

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

    app.choice_areas.clear();
    if choices_height == 0 {
        return;
    }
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

/// The detail page of one inventory item. The picture, when the rulebook
/// gives one, takes the top of the page with the text below. Page controls
/// sit on the last row, as in the panels.
fn draw_item(
    frame: &mut Frame,
    column: Rect,
    app: &mut App,
    theme: &Theme,
    image: Option<&mut Picture>,
) {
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
/// area below it. A small area keeps all the rows for the text.
fn split_image(frame: &mut Frame, area: Rect, image: Option<&mut Picture>) -> Rect {
    let Some(picture) = image else {
        return area;
    };
    if area.height < 8 {
        return area;
    }
    let height = (area.height * 2 / 5).clamp(3, 14);
    let [picture_area, text_area] =
        Layout::vertical([Constraint::Length(height), Constraint::Min(1)]).areas(area);
    picture.render(frame, picture_area);
    text_area
}

fn row_count(count: usize) -> u16 {
    u16::try_from(count).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::tests::app;
    use crate::tui::app::Action;
    use oink_core::markup;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;
    use ratatui::style::Modifier;
    use ratatui::Terminal;

    fn render(app: &mut App, width: u16, height: u16) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let theme = Theme::colored();
        let mut dice = DiceArt::new();
        terminal
            .draw(|frame| draw(frame, app, &theme, None, None, None, &mut dice))
            .unwrap();
        terminal.backend().buffer().clone()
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
        assert!(rows[15].ends_with("q quit"), "{rows:?}");

        let x = app.choice_areas[0].x;
        let selected = buffer.cell((x, first as u16)).unwrap();
        assert!(selected.modifier.contains(Modifier::REVERSED));
        let other = buffer.cell((x, first as u16 + 1)).unwrap();
        assert!(!other.modifier.contains(Modifier::REVERSED));
    }

    #[test]
    fn the_prose_column_is_capped_and_centered() {
        let mut app = app();
        let buffer = render(&mut app, 120, 16);
        let rows = lines_of(&buffer);
        let leading = rows[2].len() - rows[2].trim_start().len();
        assert_eq!(leading, (120 - MEASURE as usize) / 2);
        assert_eq!(app.choice_areas[0].width, MEASURE);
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
        assert!(rows[11].contains("Backspace back"), "{rows:?}");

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
    fn a_map_scene_labels_the_map_and_marks_the_locations() {
        let mut app = app();
        app.update(Action::Pick(0)).unwrap();
        app.update(Action::Confirm).unwrap();
        app.update(Action::Confirm).unwrap();
        let buffer = render(&mut app, 40, 12);
        let rows = lines_of(&buffer);
        assert!(
            rows.iter().any(|r| r.trim() == "Two ways down."),
            "{rows:?}"
        );
        assert!(rows.iter().any(|r| r.trim() == "valley"), "{rows:?}");
        assert!(
            rows.iter().any(|r| r.contains("1. ◆ The bridge")),
            "{rows:?}"
        );
        assert!(
            rows.iter().any(|r| r.contains("2. ◆ The scree")),
            "{rows:?}"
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
    fn the_ending_shows_the_check_line_and_the_house_line() {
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
            rows.iter().any(|r| r.contains("✦ might check")),
            "the check stays a text line: {rows:?}"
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
        assert!(rows[11].ends_with("Enter close"), "{rows:?}");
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
    fn a_tiny_window_shows_a_hint_instead_of_panicking() {
        let mut app = app();
        render(&mut app, 60, 16);
        assert_eq!(app.choice_areas.len(), 2, "the big window records choices");
        app.menu_areas = vec![(0, Rect::new(0, 2, 40, 1))];
        app.item_areas = vec![("key".to_string(), Rect::new(0, 3, 40, 1))];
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
    }
}

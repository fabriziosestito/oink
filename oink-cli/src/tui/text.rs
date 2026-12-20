//! Styled lines for the view: prose, checks, notices, choices, and the
//! status bar. Everything here is a pure function of the data and the theme.

use oink_core::markup::Run;
use oink_core::oink_rulebook::RollKind;
use oink_core::CheckRecord;
use oink_ui::reader::{outcome_word, NoticeKind, ReaderNotice};
use oink_ui::{Tone, View};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use crate::wrap;

use super::app::{DiagnosticRecord, Page, Record, StatEntry, Status};
use super::theme::Theme;

/// A prose paragraph, wrapped.
pub fn paragraph_lines(runs: &[Run], width: usize, theme: &Theme) -> Vec<Line<'static>> {
    let pieces = pieces(runs, theme.prose);
    wrap_lines(&pieces, width)
}

/// The prose and the records of a page as one list of lines, with a blank
/// line between paragraphs and before the records block.
///
/// The second list names the record each line belongs to, and `None` for
/// prose and blanks, so the view can place the debug hover targets.
pub fn page_lines(
    page: &Page,
    width: usize,
    theme: &Theme,
) -> (Vec<Line<'static>>, Vec<Option<usize>>) {
    let mut lines: Vec<Line<'static>> = Vec::new();
    let mut record_of: Vec<Option<usize>> = Vec::new();
    for paragraph in &page.paragraphs {
        let wrapped = paragraph_lines(paragraph, width, theme);
        if wrapped.is_empty() {
            continue;
        }
        if !lines.is_empty() {
            lines.push(Line::default());
            record_of.push(None);
        }
        let count = wrapped.len();
        lines.extend(wrapped);
        record_of.extend(std::iter::repeat_n(None, count));
    }
    let mut records = Vec::new();
    let mut record_of_records: Vec<Option<usize>> = Vec::new();
    for (index, record) in page.records.iter().enumerate() {
        let rendered = record_lines(record, width, theme);
        if rendered.is_empty() {
            continue;
        }
        record_of_records.extend((0..rendered.len()).map(|_| Some(index)));
        records.extend(rendered);
    }
    if !records.is_empty() {
        if !lines.is_empty() {
            lines.push(Line::default());
            record_of.push(None);
        }
        lines.extend(records);
        record_of.extend(record_of_records);
    }
    (lines, record_of)
}

/// One record: a compact passive result, a notice, or a diagnostic.
pub fn record_lines(record: &Record, width: usize, theme: &Theme) -> Vec<Line<'static>> {
    match record {
        Record::Passive { check, ability } => passive_lines(check, ability, width, theme),
        Record::Notice { notice, .. } => notice_lines(notice, width, theme),
        Record::Diagnostic(DiagnosticRecord::Check(check)) => check_lines(check, width, theme),
        Record::Diagnostic(DiagnosticRecord::Note(note)) => notice_lines(note, width, theme),
    }
}

/// One compact passive result: `⚄ Logic check: passed (6 vs 5)`, with the
/// outcome word in its color.
pub fn passive_lines(
    check: &CheckRecord,
    ability: &str,
    width: usize,
    theme: &Theme,
) -> Vec<Line<'static>> {
    let outcome = outcome_word(&check.outcome);
    let outcome_style = outcome_style(&check.outcome, theme);
    let pieces: Vec<(String, Style)> = vec![
        (
            format!("{}{ability} check: ", theme.marks.check()),
            theme.check,
        ),
        (outcome, outcome_style),
        (
            format!(" ({} vs {})", check.score, check.difficulty),
            theme.check,
        ),
    ];
    let borrowed: Vec<(&str, Style)> = pieces
        .iter()
        .map(|(text, style)| (text.as_str(), *style))
        .collect();
    wrap_lines(&borrowed, width)
}

/// One check, wrapped: dice, modifiers, score against target, and the
/// outcome in its color.
pub fn check_lines(check: &CheckRecord, width: usize, theme: &Theme) -> Vec<Line<'static>> {
    let modifiers = if check.breakdown.entries.is_empty() {
        "no modifiers".to_string()
    } else {
        check
            .breakdown
            .entries
            .iter()
            .map(|entry| format!("{} {:+}", entry.source, entry.value))
            .collect::<Vec<String>>()
            .join(", ")
    };
    let outcome = check.outcome.replace('_', " ");
    let outcome_style = outcome_style(&check.outcome, theme);
    let mut pieces: Vec<(String, Style)> = Vec::new();
    match &check.dice {
        Some(roll) => {
            let dice = match roll.kind {
                RollKind::Percentile => format!("d% {}", roll.total),
                RollKind::Sum => {
                    let faces: Vec<String> = roll
                        .dice
                        .iter()
                        .zip(roll.kept.iter())
                        .map(|(face, kept)| {
                            if *kept {
                                face.to_string()
                            } else {
                                format!("({face})")
                            }
                        })
                        .collect();
                    format!("{} = {}", faces.join(" + "), roll.total)
                }
            };
            pieces.push((
                format!(
                    "{}{} check: {dice}; {modifiers}; score {} vs {}: ",
                    theme.marks.check(),
                    check.ability,
                    check.score,
                    check.target
                ),
                theme.check,
            ));
            pieces.push((outcome, outcome_style));
            pieces.push((
                format!(", margin {:+}, {} degrees", check.margin, check.degrees),
                theme.check,
            ));
        }
        None => {
            pieces.push((
                format!(
                    "{}{} sense: {modifiers}; score {} vs {}: ",
                    theme.marks.check(),
                    check.ability,
                    check.score,
                    check.difficulty
                ),
                theme.check,
            ));
            pieces.push((outcome, outcome_style));
        }
    }
    let borrowed: Vec<(&str, Style)> = pieces
        .iter()
        .map(|(text, style)| (text.as_str(), *style))
        .collect();
    wrap_lines(&borrowed, width)
}

/// The style of an outcome word, shared with the dice overlay.
pub(super) fn outcome_style(outcome: &str, theme: &Theme) -> Style {
    match outcome {
        "critical_success" => theme.critical_success,
        "success" | "pass" => theme.success,
        "critical_failure" => theme.critical_failure,
        "failure" | "fail" => theme.failure,
        _ => theme.check,
    }
}

/// One notice, wrapped, with its sign.
pub fn notice_lines(notice: &ReaderNotice, width: usize, theme: &Theme) -> Vec<Line<'static>> {
    let style = match notice.kind {
        NoticeKind::Gain => theme.gain,
        NoticeKind::Loss => theme.loss,
        NoticeKind::Condition => theme.condition,
        NoticeKind::Note => theme.note,
    };
    let sign = theme.marks.notice(notice);
    wrap_lines(&[(sign, style), (notice.text.as_str(), style)], width)
}

/// One numbered choice, wrapped, continuation lines indented under the
/// text. The selected choice is highlighted across the full width. A map
/// choice carries a location marker before the text.
pub fn choice_lines(
    number: usize,
    runs: &[Run],
    selected: bool,
    marker: bool,
    width: usize,
    theme: &Theme,
) -> Vec<Line<'static>> {
    let label = format!("{}. ", number + 1);
    let indent = label.chars().count();
    let text_width = width.saturating_sub(indent).max(1);
    let mut pieces = pieces(runs, theme.choice);
    if marker {
        pieces.insert(0, ("◆ ", theme.choice_number));
    }
    let mut lines = Vec::new();
    for (index, line) in wrap::wrap(&pieces, text_width).into_iter().enumerate() {
        let mut spans = Vec::with_capacity(line.len() + 1);
        let (prefix, prefix_style) = if index == 0 {
            (label.clone(), theme.choice_number)
        } else {
            (" ".repeat(indent), theme.choice)
        };
        spans.push(Span::styled(prefix, prefix_style));
        spans.extend(
            line.into_iter()
                .map(|(text, style)| Span::styled(text, style)),
        );
        let mut line = Line::from(spans);
        if selected {
            let used = line.width();
            if used < width {
                line.push_span(Span::raw(" ".repeat(width - used)));
            }
            for span in &mut line.spans {
                span.style = span.style.patch(theme.choice_selected);
            }
        }
        lines.push(line);
    }
    lines
}

/// One panel line: the shared content line mapped to the theme.
///
/// The tone picks the style: body text reads as prose, secondary text as a
/// hint, and headings as the title. The emphasis markup stays.
pub fn panel_line(line: &oink_ui::Line, theme: &Theme) -> Line<'static> {
    let spans: Vec<Span<'static>> = line
        .spans
        .iter()
        .map(|span| {
            let mut style = match span.tone {
                Tone::Ink => theme.prose,
                Tone::Dim => theme.hint,
                Tone::Accent => theme.title,
            };
            if span.emphasis.bold {
                style = style.add_modifier(Modifier::BOLD);
            }
            if span.emphasis.italic {
                style = style.add_modifier(Modifier::ITALIC);
            }
            Span::styled(span.text.clone(), style)
        })
        .collect();
    Line::from(spans)
}

/// One bar's values on the left, in configuration order, and on the right
/// the first of `hints` that fits.
pub fn status_line(status: &Status, hints: &[&str], width: usize, theme: &Theme) -> Line<'static> {
    let mut spans: Vec<Span<'static>> = vec![Span::raw(" ")];
    let mut first = true;
    let mut separate = |spans: &mut Vec<Span<'static>>| {
        if !first {
            spans.push(Span::styled("  ", theme.status));
        }
        first = false;
    };
    for entry in &status.entries {
        match entry {
            StatEntry::Resource(resource) => {
                separate(&mut spans);
                spans.push(Span::styled(format!("{} ", resource.name), theme.status));
                let value = match resource.max {
                    Some(max) => format!("{}/{max}", resource.value),
                    None => resource.value.to_string(),
                };
                spans.push(Span::styled(
                    value,
                    theme.resource(resource.value, resource.max),
                ));
            }
            StatEntry::Characteristic { name, value } => {
                separate(&mut spans);
                spans.push(Span::styled(format!("{name} {value}"), theme.status));
            }
            StatEntry::Conditions(conditions) => {
                for condition in conditions {
                    separate(&mut spans);
                    spans.push(Span::styled(format!("~ {condition}"), theme.condition));
                }
            }
            StatEntry::Level(level) => {
                separate(&mut spans);
                spans.push(Span::styled(format!("Lv {level}"), theme.status));
            }
        }
    }
    let left = Line::from(spans);
    let used = left.width();
    let mut line = left;
    let fitting = hints
        .iter()
        .map(|hint| (hint, hint.chars().count()))
        .find(|(_, hint_width)| used + 2 + hint_width <= width);
    if let Some((hint, hint_width)) = fitting {
        line.push_span(Span::raw(" ".repeat(width - used - hint_width)));
        line.push_span(Span::styled(hint.to_string(), theme.hint));
    }
    line
}

/// The label drawn on a bar button for a fixed page.
pub fn view_button_label(view: View) -> &'static str {
    match view {
        View::Sheet => "Sheet",
        View::Map => "Map",
        View::Inventory => "Inventory",
        View::Log => "Log",
        View::Menu => "Menu",
        View::Reader => "",
    }
}

/// The bar buttons as one line of padded labels, with the cell offset and
/// width of each button so the view can record its click target.
pub fn buttons_line(buttons: &[View], theme: &Theme) -> (Line<'static>, Vec<(View, usize, usize)>) {
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut areas = Vec::new();
    let mut x = 0;
    for view in buttons {
        let label = format!(" {} ", view_button_label(*view));
        let width = label.chars().count();
        spans.push(Span::styled(label, theme.hint));
        areas.push((*view, x, width));
        x += width;
    }
    (Line::from(spans), areas)
}

/// Runs as styled fragments on top of `base`.
fn pieces(runs: &[Run], base: Style) -> Vec<(&str, Style)> {
    runs.iter()
        .map(|run| {
            let mut style = base;
            if run.emphasis.bold {
                style = style.add_modifier(Modifier::BOLD);
            }
            if run.emphasis.italic {
                style = style.add_modifier(Modifier::ITALIC);
            }
            (run.text.as_str(), style)
        })
        .collect()
}

fn wrap_lines(pieces: &[(&str, Style)], width: usize) -> Vec<Line<'static>> {
    wrap::wrap(pieces, width)
        .into_iter()
        .map(|line| {
            Line::from(
                line.into_iter()
                    .map(|(text, style)| Span::styled(text, style))
                    .collect::<Vec<Span<'static>>>(),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::ResourceStatus;
    use oink_core::markup;
    use oink_core::oink_rulebook::{Breakdown, DiceRoll, Die};
    use oink_ui::reader::NoticeSubject;

    #[test]
    fn marks_name_what_a_notice_is_about() {
        let item = ReaderNotice {
            kind: NoticeKind::Gain,
            subject: NoticeSubject::Item,
            text: "Added to inventory: Rope".to_string(),
        };
        let unicode = Theme::colored();
        let nerd = Theme {
            marks: super::super::theme::Marks::Nerd,
            ..unicode
        };
        assert_eq!(
            text(&notice_lines(&item, 80, &unicode)[0]),
            "▣ Added to inventory: Rope"
        );
        assert_eq!(
            text(&notice_lines(&item, 80, &nerd)[0]),
            "\u{f0726} Added to inventory: Rope"
        );
    }

    fn text(line: &Line<'_>) -> String {
        line.spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect()
    }

    fn check(outcome: &str, dice: Option<DiceRoll>) -> CheckRecord {
        let mut breakdown = Breakdown::default();
        breakdown.push("might", 1);
        CheckRecord {
            ability: "might".to_string(),
            difficulty: 7,
            outcome: outcome.to_string(),
            pool: "2d6".to_string(),
            score: 9,
            target: 7,
            margin: 2,
            degrees: 1,
            dice,
            breakdown,
        }
    }

    #[test]
    fn prose_keeps_emphasis_through_wrapping() {
        let theme = Theme::colored();
        let runs = markup::parse("A door, and a *long* corridor behind it.");
        let lines = paragraph_lines(&runs, 20, &theme);
        assert_eq!(
            lines.iter().map(text).collect::<Vec<String>>(),
            vec!["A door, and a long", "corridor behind it."]
        );
        let italic = lines[0]
            .spans
            .iter()
            .find(|span| span.content == "long")
            .expect("the emphasized word is its own span");
        assert!(italic.style.add_modifier.contains(Modifier::ITALIC));
    }

    #[test]
    fn active_checks_show_dice_and_color_the_outcome() {
        let theme = Theme::colored();
        let roll = DiceRoll {
            kind: RollKind::Sum,
            die: Die::D6,
            dice: vec![3, 5, 2],
            kept: vec![true, true, false],
            total: 8,
        };
        let lines = check_lines(&check("critical_success", Some(roll)), 200, &theme);
        assert_eq!(lines.len(), 1);
        assert_eq!(
            text(&lines[0]),
            "⚄ might check: 3 + 5 + (2) = 8; might +1; score 9 vs 7: critical success, margin +2, 1 degrees"
        );
        let outcome = lines[0]
            .spans
            .iter()
            .find(|span| span.content == "critical success")
            .unwrap();
        assert_eq!(outcome.style, theme.critical_success);
    }

    #[test]
    fn passive_checks_show_one_compact_line() {
        let theme = Theme::colored();
        let lines = passive_lines(&check("fail", None), "Might", 200, &theme);
        assert_eq!(lines.len(), 1);
        assert_eq!(text(&lines[0]), "⚄ Might check: failed (9 vs 7)");
        let outcome = lines[0]
            .spans
            .iter()
            .find(|span| span.content.trim() == "failed")
            .unwrap();
        assert_eq!(outcome.style, theme.failure);

        let lines = passive_lines(&check("pass", None), "Might", 200, &theme);
        let outcome = lines[0]
            .spans
            .iter()
            .find(|span| span.content.trim() == "passed")
            .unwrap();
        assert_eq!(outcome.style, theme.success);
    }

    #[test]
    fn notices_carry_their_mark() {
        let theme = Theme::colored();
        let notice = ReaderNotice {
            kind: NoticeKind::Loss,
            subject: NoticeSubject::Resource,
            text: "Health: 10 → 3".to_string(),
        };
        let lines = notice_lines(&notice, 80, &theme);
        assert_eq!(text(&lines[0]), "▼ Health: 10 → 3");
        assert_eq!(lines[0].spans[0].style, theme.loss);
    }

    #[test]
    fn a_note_diagnostic_carries_its_dim_mark() {
        let theme = Theme::colored();
        let notice = ReaderNotice {
            kind: NoticeKind::Note,
            subject: NoticeSubject::Rules,
            text: "Environment entered: Dark".to_string(),
        };
        let lines = notice_lines(&notice, 80, &theme);
        assert_eq!(text(&lines[0]), "⚙ Environment entered: Dark");
        assert_eq!(lines[0].spans[0].style, theme.note);
    }

    #[test]
    fn panel_lines_take_their_tone_and_emphasis() {
        use oink_ui::Panel;
        let theme = Theme::colored();
        let lines = Panel::log(["entry"], 40).lines;
        assert_eq!(lines.len(), 1);
        let drawn = panel_line(&lines[0], &theme);
        assert_eq!(
            drawn.spans[0].style, theme.prose,
            "body text reads as prose"
        );

        let heading = oink_ui::Span {
            text: "Characteristics".to_string(),
            emphasis: oink_core::markup::Emphasis::default(),
            tone: Tone::Accent,
        };
        let line = oink_ui::Line {
            spans: vec![heading],
            choice: None,
            item: None,
            page_break: false,
        };
        let drawn = panel_line(&line, &theme);
        assert_eq!(drawn.spans[0].style, theme.title);
    }

    #[test]
    fn choices_number_the_first_line_and_indent_the_rest() {
        let theme = Theme::colored();
        let runs = markup::parse("Open the heavy door and step through");
        let lines = choice_lines(0, &runs, false, false, 20, &theme);
        assert_eq!(
            lines.iter().map(text).collect::<Vec<String>>(),
            vec!["1. Open the heavy", "   door and step", "   through"]
        );
        assert_eq!(lines[0].spans[0].style, theme.choice_number);

        let selected = choice_lines(1, &runs, true, false, 20, &theme);
        assert!(selected.iter().all(|line| line.width() == 20));
        assert!(selected[0]
            .spans
            .iter()
            .all(|span| span.style.add_modifier.contains(Modifier::REVERSED)));
    }

    #[test]
    fn a_map_choice_carries_the_location_marker() {
        let theme = Theme::colored();
        let runs = markup::parse("The rope bridge");
        let lines = choice_lines(0, &runs, false, true, 40, &theme);
        assert_eq!(text(&lines[0]), "1. ◆ The rope bridge");
        assert_eq!(lines[0].spans[1].style, theme.choice_number);
    }

    #[test]
    fn the_status_bar_lists_the_sheet_and_right_aligns_the_hints() {
        let theme = Theme::colored();
        let status = Status {
            entries: vec![
                StatEntry::Resource(ResourceStatus {
                    name: "Health".to_string(),
                    value: 3,
                    max: Some(10),
                }),
                StatEntry::Conditions(vec!["Bruised".to_string()]),
                StatEntry::Level(2),
            ],
        };
        let line = status_line(&status, &["press q to quit", "q quit"], 40, &theme);
        assert_eq!(text(&line), " Health 3/10  ~ Bruised  Lv 2     q quit");
        assert_eq!(line.width(), 40);
        let value = line
            .spans
            .iter()
            .find(|span| span.content == "3/10")
            .unwrap();
        assert_eq!(value.style, theme.resource_half);

        let wide = status_line(&status, &["press q to quit", "q quit"], 50, &theme);
        assert!(text(&wide).ends_with("press q to quit"), "{}", text(&wide));

        let narrow = status_line(&status, &["press q to quit", "q quit"], 30, &theme);
        assert_eq!(text(&narrow), " Health 3/10  ~ Bruised  Lv 2");
    }

    #[test]
    fn the_bar_buttons_pad_their_labels_and_report_offsets() {
        let theme = Theme::colored();
        let (line, areas) = buttons_line(&[View::Sheet, View::Map, View::Menu], &theme);
        assert_eq!(text(&line), " Sheet  Map  Menu ");
        assert_eq!(areas[0], (View::Sheet, 0, 7));
        assert_eq!(areas[1], (View::Map, 7, 5));
        assert_eq!(areas[2], (View::Menu, 12, 6));
        assert_eq!(line.width(), 18);
    }
}

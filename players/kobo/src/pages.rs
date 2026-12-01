//! Prose blocks and the pagination that makes them fit a page.
//!
//! The scene is a list of blocks: one per prose paragraph and one per check
//! record. A block carries plain text and its emphasis spans. Cobalt measures
//! and wraps prose itself, so this module asks `kobo_ui::paginate` for the
//! pages and then maps every paginated piece back to the blocks it came from.
//! That keeps the emphasis of a paragraph that the paginator split.

use kobo_sdk::{DisplayMetrics, ParagraphPresentation, ProseArea, RichTextSpan, TextPresentation};
use kobo_ui::Face;
use oink_core::markup::Run;

/// One paragraph, ready for one rich-text node.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Block {
    pub text: String,
    pub spans: Vec<RichTextSpan>,
}

impl Block {
    /// Build a block from parsed markup runs.
    pub fn from_runs(runs: &[Run]) -> Self {
        let mut text = String::new();
        let mut spans = Vec::new();
        for run in runs {
            let start = text.len();
            text.push_str(&run.text);
            let end = text.len();
            if run.emphasis.bold || run.emphasis.italic {
                let presentation = TextPresentation {
                    strong: run.emphasis.bold,
                    emphasis: run.emphasis.italic,
                    ..TextPresentation::default()
                };
                // Two runs of the same style touch often, because markup
                // closes and opens at a word boundary. One span is cheaper
                // than two and draws the same.
                let joined = spans.last_mut().is_some_and(|last: &mut RichTextSpan| {
                    if last.end == start && last.presentation == presentation {
                        last.end = end;
                        true
                    } else {
                        false
                    }
                });
                if !joined {
                    spans.push(RichTextSpan {
                        start,
                        end,
                        presentation,
                    });
                }
            }
        }
        Self { text, spans }
    }

    /// A plain block, no emphasis.
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            spans: Vec::new(),
        }
    }

    /// True when the block has no visible text.
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// The paragraph presentation every block uses.
    pub fn presentation() -> ParagraphPresentation {
        ParagraphPresentation::default()
    }
}

/// The page area for prose, reserve taken off the bottom for anything drawn
/// below the text, such as the choice rows.
pub fn area(metrics: DisplayMetrics, nav_bar: bool, reserve: i32) -> ProseArea {
    let mut area = metrics.prose_area_in(true, nav_bar, Face::Reading);
    area.height = area
        .height
        .saturating_sub(metrics.status_band_height())
        .saturating_sub(metrics.page_position_band())
        .saturating_sub(reserve)
        .max(1);
    area
}

/// Paginate the blocks into pages of blocks.
///
/// A paragraph that does not fit is split by the paginator. The pieces come
/// back as separate blocks, with the emphasis spans of each piece rebased on
/// its own text.
pub fn paginate(
    metrics: DisplayMetrics,
    blocks: &[Block],
    nav_bar: bool,
    reserve: i32,
) -> Vec<Vec<Block>> {
    if blocks.is_empty() {
        return Vec::new();
    }
    let mut flat = String::new();
    let mut offsets = Vec::with_capacity(blocks.len());
    for (index, block) in blocks.iter().enumerate() {
        if index > 0 {
            flat.push_str("\n\n");
        }
        offsets.push(flat.len());
        flat.push_str(&block.text);
    }
    let pages = kobo_ui::paginate(&flat, area(metrics, nav_bar, reserve));
    let mut cursor = 0;
    let mut out = Vec::with_capacity(pages.len());
    for page in pages {
        let mut pieces = Vec::with_capacity(page.len());
        for paragraph in page {
            // The paginator trims and normalises whitespace, so the piece is
            // found forward from the last one rather than assumed to start
            // at a fixed offset. A miss costs the emphasis, not the text.
            let found = flat[cursor..]
                .find(paragraph.as_str())
                .map(|at| cursor + at);
            match found {
                Some(start) => {
                    let end = start + paragraph.len();
                    cursor = end;
                    pieces.push(Block {
                        text: paragraph,
                        spans: spans_within(blocks, &offsets, start, end),
                    });
                }
                None => pieces.push(Block::plain(paragraph)),
            }
        }
        if !pieces.is_empty() {
            out.push(pieces);
        }
    }
    out
}

/// Every span of the source blocks that falls inside `start..end`, moved to
/// the range of a page piece.
fn spans_within(
    blocks: &[Block],
    offsets: &[usize],
    start: usize,
    end: usize,
) -> Vec<RichTextSpan> {
    let mut spans = Vec::new();
    for (block, offset) in blocks.iter().zip(offsets) {
        let block_end = offset + block.text.len();
        if block_end <= start || *offset >= end {
            continue;
        }
        for span in &block.spans {
            let span_start = offset + span.start;
            let span_end = offset + span.end;
            let clipped_start = span_start.max(start);
            let clipped_end = span_end.min(end);
            if clipped_start < clipped_end {
                spans.push(RichTextSpan {
                    start: clipped_start - start,
                    end: clipped_end - start,
                    presentation: span.presentation,
                });
            }
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;
    use kobo_sdk::CLARA_BW_METRICS;
    use oink_core::markup::Emphasis;

    fn runs(parts: &[(&str, bool, bool)]) -> Vec<Run> {
        parts
            .iter()
            .map(|(text, bold, italic)| Run {
                text: (*text).to_string(),
                emphasis: Emphasis {
                    bold: *bold,
                    italic: *italic,
                },
            })
            .collect()
    }

    #[test]
    fn runs_become_one_text_with_spans() {
        let block = Block::from_runs(&runs(&[
            ("A ", false, false),
            ("dark", true, false),
            (" door", false, false),
        ]));
        assert_eq!(block.text, "A dark door");
        assert_eq!(block.spans.len(), 1);
        assert_eq!(
            &block.text[block.spans[0].start..block.spans[0].end],
            "dark"
        );
        assert!(block.spans[0].presentation.strong);
    }

    #[test]
    fn touching_spans_of_one_style_join() {
        let block = Block::from_runs(&runs(&[
            ("one", true, false),
            (" two", true, false),
            (" three", false, true),
        ]));
        assert_eq!(block.spans.len(), 2);
        assert_eq!(
            &block.text[block.spans[0].start..block.spans[0].end],
            "one two"
        );
        assert!(block.spans[1].presentation.emphasis);
    }

    #[test]
    fn a_long_paragraph_is_split_and_keeps_its_emphasis() {
        let mut block = Block {
            text: format!("{} **bold** {}", "word ".repeat(400), "tail ".repeat(50)),
            ..Block::default()
        };
        // Spans are built by hand here because the markup was written as text.
        let start = block.text.find("bold").unwrap();
        block.spans.push(RichTextSpan {
            start,
            end: start + 4,
            presentation: TextPresentation {
                strong: true,
                ..TextPresentation::default()
            },
        });
        let pages = paginate(CLARA_BW_METRICS, &[block.clone()], true, 0);
        assert!(pages.len() > 1, "the paragraph must not fit one page");
        let mut seen = false;
        for page in &pages {
            for piece in page {
                assert!(!piece.text.is_empty());
                for span in &piece.spans {
                    assert!(span.start < span.end && span.end <= piece.text.len());
                    assert_eq!(&piece.text[span.start..span.end], "bold");
                    seen = true;
                }
            }
        }
        assert!(seen, "the emphasised word survives pagination");
    }

    #[test]
    fn paragraphs_stay_separate_pieces() {
        let blocks = vec![
            Block::plain("The first paragraph."),
            Block::plain("The second paragraph."),
        ];
        let pages = paginate(CLARA_BW_METRICS, &blocks, true, 0);
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].len(), 2);
    }
}

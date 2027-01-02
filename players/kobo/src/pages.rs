//! Prose blocks and the pagination that makes them fit a page.
//!
//! The scene is a list of blocks: one per prose paragraph and one per check
//! record. A block carries plain text and its emphasis spans. Cobalt measures
//! and wraps prose itself, so this module asks `kobo_ui::paginate` for the
//! pages and then maps every paginated piece back to the blocks it came from.
//! That keeps the emphasis of a paragraph that the paginator split.

use kobo_sdk::{
    DisplayMetrics, ParagraphPresentation, ProseArea, QuoteRole, RichTextSpan, TextPresentation,
};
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

    pub fn styled(parts: &[(&str, TextPresentation)]) -> Self {
        let mut text = String::new();
        let mut spans = Vec::new();
        for (part, presentation) in parts {
            let start = text.len();
            text.push_str(part);
            if *presentation != TextPresentation::default() {
                spans.push(RichTextSpan {
                    start,
                    end: text.len(),
                    presentation: *presentation,
                });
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
/// `first_page` is room taken off the first page only, for something drawn
/// once above the prose, such as the scene picture. `reserve` is room taken
/// off every page, for the choice rows under the last one.
///
/// The paginator carries each block's index through the break, so a split
/// paragraph keeps its emphasis without searching the text for itself.
pub fn paginate(
    metrics: DisplayMetrics,
    blocks: &[Block],
    nav_bar: bool,
    first_page: i32,
    reserve: i32,
) -> Vec<Vec<Block>> {
    if blocks.is_empty() {
        return Vec::new();
    }
    let paragraphs: Vec<(u32, u8, QuoteRole, &str)> = blocks
        .iter()
        .enumerate()
        .map(|(index, block)| {
            (
                u32::try_from(index).unwrap_or(u32::MAX),
                0,
                QuoteRole::Body,
                block.text.as_str(),
            )
        })
        .collect();
    let pages = kobo_ui::paginate_tagged_below(
        &paragraphs,
        &metrics,
        area(metrics, nav_bar, reserve),
        first_page,
    );
    // A paragraph split across a page break arrives as several pieces, so the
    // search for a piece starts where the previous piece of that block ended.
    let mut cursors: std::collections::BTreeMap<u32, usize> = std::collections::BTreeMap::new();
    let mut out = Vec::with_capacity(pages.len());
    for page in pages {
        let mut pieces = Vec::with_capacity(page.len());
        for (index, _depth, _role, text) in page {
            let Some(block) = blocks.get(usize::try_from(index).unwrap_or(usize::MAX)) else {
                continue;
            };
            let from = cursors.get(&index).copied().unwrap_or(0);
            let (start, end) = place(&block.text, from, &text);
            cursors.insert(index, end);
            pieces.push(Block {
                spans: rebase(&block.spans, start, end),
                text: block.text[start..end].replace('\n', " "),
            });
        }
        if !pieces.is_empty() {
            out.push(pieces);
        }
    }
    out
}

/// Where a piece stands in its block, at or after `from`. The paginator breaks
/// lines at spaces, so the spaces of the two can differ.
fn place(text: &str, from: usize, piece: &str) -> (usize, usize) {
    let mut letters = text[from..]
        .char_indices()
        .filter(|(_, letter)| !letter.is_whitespace())
        .map(|(at, letter)| (from + at, from + at + letter.len_utf8()));
    let count = piece
        .chars()
        .filter(|letter| !letter.is_whitespace())
        .count();
    let Some((start, mut end)) = letters.next().filter(|_| count > 0) else {
        return (from, from);
    };
    if let Some((_, last)) = letters.take(count - 1).last() {
        end = last;
    }
    (start, end)
}

/// The spans of one block that fall inside `start..end`, moved to a piece.
fn rebase(spans: &[RichTextSpan], start: usize, end: usize) -> Vec<RichTextSpan> {
    let mut out = Vec::new();
    for span in spans {
        let clipped_start = span.start.max(start);
        let clipped_end = span.end.min(end);
        if clipped_start < clipped_end {
            out.push(RichTextSpan {
                start: clipped_start - start,
                end: clipped_end - start,
                presentation: span.presentation,
            });
        }
    }
    out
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
    fn a_long_text_with_double_spaces_and_accents_loses_nothing() {
        let words = [
            "città", "la", "notte", "è", "perché", "“no”", "mago", "salì", "più",
        ];
        let mut random: u64 = 99;
        for length in 0..100 {
            let mut text = String::new();
            while text.len() < 1500 + 40 * (length % 60) {
                random ^= random << 13;
                random ^= random >> 7;
                random ^= random << 17;
                text += words[(random >> 9) as usize % words.len()];
                text += if random.is_multiple_of(9) { ".  " } else { " " };
            }
            let blocks = [Block::plain(text.as_str())];
            let pages = paginate(CLARA_BW_METRICS, &blocks, true, 0, 0);
            let letters = |text: &str| text.split_whitespace().collect::<String>();
            let shown: String = pages
                .iter()
                .flatten()
                .map(|block| letters(&block.text))
                .collect();
            assert_eq!(shown, letters(&text));
        }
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
        let pages = paginate(CLARA_BW_METRICS, &[block.clone()], true, 0, 0);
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
        let pages = paginate(CLARA_BW_METRICS, &blocks, true, 0, 0);
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].len(), 2);
    }
}

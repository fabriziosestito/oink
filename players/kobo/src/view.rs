//! The screens.
//!
//! Every screen is a description: the runtime decides how it reaches the
//! panel. The reading page is prose paginated by the SDK's own measure, with
//! the choices as rows under the last page, so a page never runs off the
//! bottom. The other screens are list pages built from `oink-ui::content`,
//! the same panels the terminal player shows.

use kobo_sdk::{Chrome, Context, DisplayMetrics, Glyph, RowLead, Screen, ScreenBuilder};

use crate::pages::{self, Block};
use crate::story::Story;
use crate::{App, Panel, View, DEMO_LABEL, SLOTS};

impl App {
    /// Build the screen for the current state and hand it to the runtime.
    pub fn show(&mut self, context: &mut Context) {
        self.prepare_picture(context);
        let screen = self.screen(context);
        context.set_screen(screen);
    }

    fn screen(&self, context: &Context) -> Screen {
        match self.view {
            View::Library => self.library_screen(context),
            View::Loading => self.loading_screen(),
            View::Reading => self.reading_screen(context),
            View::Panel(panel) => self.panel_screen(context, panel),
            View::Panels => self.panels_screen(),
            View::Menu => self.menu_screen(context),
        }
    }

    fn loading_screen(&self) -> Screen {
        let what = self.downloading.clone();
        let message = match self.progress {
            Some((done, total)) if total > 0 => {
                let percentage = u64::from(done) * 100 / u64::from(total);
                format!("Loading {what}: {percentage}%")
            }
            _ => format!("Loading {what}…"),
        };
        ScreenBuilder::new("loading")
            .top_bar("oink")
            .heading("oink")
            .text(message)
            .progress(self.progress_percent())
            .build()
    }

    fn progress_percent(&self) -> u8 {
        match self.progress {
            Some((done, total)) if total > 0 => {
                u8::try_from(u64::from(done) * 100 / u64::from(total)).unwrap_or(100)
            }
            _ => 0,
        }
    }

    fn library_screen(&self, context: &Context) -> Screen {
        let mut rows: Vec<(String, String, String, RowLead)> = vec![(
            "open-demo".to_owned(),
            DEMO_LABEL.to_owned(),
            "Built in. Plays offline.".to_owned(),
            RowLead::Icon(Glyph::Book),
        )];
        for (index, (name, _bytes)) in self.library.iter().enumerate() {
            rows.push((
                format!("open.{index}"),
                bundle_label(name),
                "On the shelf.".to_owned(),
                RowLead::Icon(Glyph::Book),
            ));
        }
        let pairs: Vec<(&str, &str)> = rows
            .iter()
            .map(|(_, title, summary, _)| (title.as_str(), summary.as_str()))
            .collect();
        let pages = context.paginate_rows(&pairs, true);
        let page = self.library_page.min(pages.len().saturating_sub(1));
        let shown: Vec<(String, String, String, RowLead)> = pages
            .get(page)
            .map(|indices| {
                indices
                    .iter()
                    .filter_map(|index| rows.get(*index).cloned())
                    .collect()
            })
            .unwrap_or_default();

        let mut builder = ScreenBuilder::new("library")
            .top_bar("oink")
            .heading("oink")
            .text("Gamebooks for e-ink. The demo is built in. Your own bundles arrive from the computer.")
            .section("Bundles")
            .rows(shown);
        if pages.len() > 1 {
            builder = builder
                .page_turns("library-back", "library-next")
                .page_position(
                    u16::try_from(page + 1).unwrap_or(u16::MAX),
                    u16::try_from(pages.len()).unwrap_or(u16::MAX),
                );
        }
        builder = bottom_actions(builder, vec![("refresh", "Refresh")], context.metrics());
        match &self.notice {
            Some((level, message)) => builder
                .banner(*level, message)
                .primary_button("retry", "Try again"),
            None => builder,
        }
        .build()
    }

    fn reading_screen(&self, context: &Context) -> Screen {
        let Some(story) = &self.story else {
            return ScreenBuilder::new("empty")
                .top_bar("oink")
                .empty_state("No bundle is open. Choose one from the library.")
                .build();
        };
        if story.ended() {
            return self.ending_screen(context, story);
        }
        let metrics = context.metrics();
        let choices = story.choice_texts();
        let rows = choice_rows(&choices);
        let pages = reading_pages(self, metrics, story);
        let page = story.page.min(pages.len().saturating_sub(1));
        let last = page + 1 >= pages.len();

        let mut builder = ScreenBuilder::new("reading")
            .top_bar(self.title_line(story))
            .reading(true)
            .owns_back(true);
        // The picture stands above the first page only: the pages after it
        // are the rest of the scene's words, with the picture's room back.
        if page == 0 {
            if let Some(picture) = self.picture() {
                builder = builder.picture(*picture, IMAGE_MM);
            }
        }
        for block in pages.get(page).map(Vec::as_slice).unwrap_or(&[]) {
            builder = builder.rich_text(&block.text, block.spans.clone(), Block::presentation());
        }
        if last && !rows.is_empty() {
            builder = builder.rows(rows);
        }
        if pages.len() > 1 {
            builder = builder.page_turns("page-back", "page-next").page_position(
                u16::try_from(page + 1).unwrap_or(u16::MAX),
                u16::try_from(pages.len()).unwrap_or(u16::MAX),
            );
        }
        let buttons = story.buttons();
        if !buttons.is_empty() {
            // A bar of five destinations does not fit a Clara panel: the
            // runtime keeps three and reports the rest as truncated. One
            // action opens the fixed pages instead, in their configured
            // order, and every one of them stays reachable.
            builder = builder.top_bar_action("panels", "Panels");
        }
        if let Some((level, message)) = &self.notice {
            builder = builder.banner(*level, message);
        }
        builder.build()
    }

    fn ending_screen(&self, context: &Context, story: &Story) -> Screen {
        let metrics = context.metrics();
        let reserve = block_height(
            metrics,
            &ScreenBuilder::new("measure")
                .primary_button("to-library", "Back to the library")
                .build(),
        );
        let mut blocks = story.blocks.clone();
        blocks.push(Block::plain(crate::story::THE_END_LINE));
        let pages = pages::paginate(metrics, &blocks, true, 0, reserve);
        let page = story.page.min(pages.len().saturating_sub(1));
        // The runtime draws Back, so the ending has no button of its own with
        // the same meaning.
        let mut builder = ScreenBuilder::new("ending")
            .top_bar(self.title_line(story))
            .heading("The End")
            .reading(true)
            .owns_back(true);
        for block in pages.get(page).map(Vec::as_slice).unwrap_or(&[]) {
            builder = builder.rich_text(&block.text, block.spans.clone(), Block::presentation());
        }
        if page + 1 < pages.len() {
            builder = builder.page_turns("page-back", "page-next").page_position(
                u16::try_from(page + 1).unwrap_or(u16::MAX),
                u16::try_from(pages.len()).unwrap_or(u16::MAX),
            );
        }
        builder.build()
    }

    fn panel_screen(&self, context: &Context, panel: Panel) -> Screen {
        let Some(story) = &self.story else {
            return ScreenBuilder::new("empty")
                .top_bar("oink")
                .empty_state("No bundle is open.")
                .build();
        };
        let blocks = panel_blocks(story, panel);
        let headings: Vec<String> = panel_headings(story, panel);
        let pages = pages::paginate(context.metrics(), &blocks, true, 0, 0);
        let page = self.panel_page.min(pages.len().saturating_sub(1));
        let mut builder = ScreenBuilder::new("panel")
            .top_bar(panel.label())
            .heading(panel.label())
            .reading(false)
            .owns_back(true);
        for block in pages.get(page).map(Vec::as_slice).unwrap_or(&[]) {
            // A group heading is set as a section. The paginator splits text
            // and does not carry the mark, so the text itself identifies it.
            builder = if headings.contains(&block.text) {
                builder.section(block.text.clone())
            } else {
                builder.text(block.text.clone())
            };
        }
        if pages.len() > 1 {
            builder = builder
                .page_turns("panel-back", "panel-next")
                .page_position(
                    u16::try_from(page + 1).unwrap_or(u16::MAX),
                    u16::try_from(pages.len()).unwrap_or(u16::MAX),
                );
        }
        builder.build()
    }

    /// The list of fixed pages, in the order the `ui` block names them.
    fn panels_screen(&self) -> Screen {
        let Some(story) = &self.story else {
            return ScreenBuilder::new("empty")
                .top_bar("Panels")
                .empty_state("No bundle is open.")
                .build();
        };
        let mut rows: Vec<(String, String, String, RowLead)> = story
            .buttons()
            .iter()
            .filter_map(|name| panel_action(name))
            .enumerate()
            .map(|(index, panel)| {
                (
                    format!("panel.{}", panel.button()),
                    panel.label().to_owned(),
                    panel_hint(panel).to_owned(),
                    RowLead::Number(u16::try_from(index + 1).unwrap_or(1)),
                )
            })
            .collect();
        rows.push((
            "menu".to_owned(),
            "Save and load".to_owned(),
            format!("{SLOTS} save slots."),
            RowLead::Number(u16::try_from(rows.len() + 1).unwrap_or(1)),
        ));
        ScreenBuilder::new("panels")
            .top_bar("Panels")
            .heading("Panels")
            .rows(rows)
            .owns_back(true)
            .build()
    }

    fn menu_screen(&self, context: &Context) -> Screen {
        let mut rows: Vec<(String, String, String, RowLead)> = Vec::new();
        for slot in 1..=SLOTS {
            rows.push((
                format!("save.{slot}"),
                format!("Save to slot {slot}"),
                "Replaces the slot.".to_owned(),
                RowLead::Icon(Glyph::Bookmark),
            ));
        }
        for slot in 1..=SLOTS {
            rows.push((
                format!("load.{slot}"),
                format!("Load slot {slot}"),
                "Returns to the saved scene.".to_owned(),
                RowLead::Icon(Glyph::Book),
            ));
        }
        let mut builder = ScreenBuilder::new("menu")
            .top_bar("Menu")
            .heading("Menu")
            .section("Save and load")
            .rows(rows);
        // A failed or empty load is a notice, and it outranks the note that
        // says the last save worked.
        if let Some((level, message)) = &self.notice {
            builder = builder.banner(*level, message.clone());
        } else if let Some(note) = &self.menu_note {
            builder = builder.banner(kobo_sdk::BannerLevel::Success, note.clone());
        }
        builder = bottom_actions(
            builder,
            vec![("to-reading", "Back to the story")],
            context.metrics(),
        );
        builder.build()
    }

    /// The top bar: the game title.
    ///
    /// The sheet values are the first block of the page instead, so they are
    /// measured with the prose and the bar stays one short line.
    fn title_line(&self, story: &Story) -> String {
        story.title.clone()
    }
}

/// The lines of a fixed page, as paginated blocks.
pub fn panel_blocks(story: &Story, panel: Panel) -> Vec<Block> {
    let lines = match panel {
        Panel::Sheet => story.sheet_lines(),
        Panel::Map => story.map_lines(),
        Panel::Inventory => story.inventory_lines(),
        Panel::Log => story.log_lines(),
    };
    lines
        .into_iter()
        .map(|line| Block::plain(line.text))
        .collect()
}

/// The group headings of a fixed page.
fn panel_headings(story: &Story, panel: Panel) -> Vec<String> {
    let lines = match panel {
        Panel::Sheet => story.sheet_lines(),
        Panel::Map => story.map_lines(),
        Panel::Inventory => story.inventory_lines(),
        Panel::Log => story.log_lines(),
    };
    lines
        .into_iter()
        .filter(|line| line.heading)
        .map(|line| line.text)
        .collect()
}

/// The tallest a scene picture may be, in whole millimetres.
pub const IMAGE_MM: u16 = 50;
/// The same height in tenths of a millimetre, for the metrics.
pub const IMAGE_TENTHS_MM: i32 = IMAGE_MM as i32 * 10;

/// The pages of the current reading screen.
///
/// One function builds them, so the page count the app keeps and the page it
/// draws can never disagree. The choice rows and the picture take their space
/// off the prose before it is measured.
pub fn reading_pages(app: &App, metrics: DisplayMetrics, story: &Story) -> Vec<Vec<Block>> {
    let rows = choice_rows(&story.choice_texts());
    let mut blocks = story.blocks.clone();
    let mut first_page = 0;
    match app.picture() {
        Some(picture) => {
            first_page = block_height(
                metrics,
                &ScreenBuilder::new("measure")
                    .picture(*picture, IMAGE_MM)
                    .build(),
            );
        }
        // A scene with a picture the player cannot show keeps its words: the
        // `# alt:` text stands where the picture would be.
        None => {
            if let Some(alt) = &story.scene.alt {
                blocks.insert(0, Block::plain(format!("[ {alt} ]")));
            }
        }
    }
    let reserve = if rows.is_empty() {
        0
    } else {
        block_height(metrics, &ScreenBuilder::new("measure").rows(rows).build())
    };
    pages::paginate(metrics, &blocks, true, first_page, reserve)
}

/// What a fixed page shows, in one line.
fn panel_hint(panel: Panel) -> &'static str {
    match panel {
        Panel::Sheet => "Characteristics, abilities, perks, conditions, spells.",
        Panel::Map => "The active map.",
        Panel::Inventory => "The items carried.",
        Panel::Log => "What the story changed, newest first.",
    }
}

/// The height a block of its own takes on the page.
pub fn block_height(metrics: DisplayMetrics, screen: &Screen) -> i32 {
    screen
        .layout_with(&metrics, &Chrome::measuring(true))
        .content_used()
}

/// Put the application's actions on the screen.
///
/// A bar needs at least two destinations and the panel sets a maximum, so one
/// action goes to the top bar and a long list keeps only what fits. A bar of
/// one is refused by the wire, and a bar wider than the panel is not a bar.
pub fn bottom_actions<N, L>(
    builder: ScreenBuilder,
    actions: Vec<(N, L)>,
    metrics: DisplayMetrics,
) -> ScreenBuilder
where
    N: AsRef<str>,
    L: Into<String>,
{
    let mut actions = actions;
    match actions.len() {
        0 => builder,
        1 => {
            let (name, label) = actions.remove(0);
            builder.top_bar_action(name, label)
        }
        count => {
            let limit = metrics.max_nav_destinations().max(2).min(count);
            // A destination the bar cannot show is reported as truncated, so
            // a caller with more actions than room opens a screen instead.
            builder.action_bar(actions.into_iter().take(limit))
        }
    }
}

/// The choice rows of the current scene.
pub fn choice_rows(choices: &[String]) -> Vec<(String, String, String, RowLead)> {
    choices
        .iter()
        .enumerate()
        .map(|(index, text)| {
            (
                format!("choice.{index}"),
                text.clone(),
                String::new(),
                RowLead::Number(u16::try_from(index + 1).unwrap_or(1)),
            )
        })
        .collect()
}

/// The name the library shows for a shelf file.
pub fn bundle_label(name: &str) -> String {
    name.strip_suffix(".oink")
        .unwrap_or(name)
        .trim_start_matches('.')
        .to_owned()
}

/// The action that opens a panel, when `name` is one this player knows.
pub fn panel_action(name: &str) -> Option<Panel> {
    Panel::from_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shelf_name_loses_its_suffix() {
        assert_eq!(bundle_label("high-pass.oink"), "high-pass");
        assert_eq!(bundle_label(".hidden.oink"), "hidden");
        assert_eq!(bundle_label("plain"), "plain");
    }

    #[test]
    fn panel_names_map_to_panels() {
        assert_eq!(panel_action("sheet"), Some(Panel::Sheet));
        assert_eq!(panel_action("menu"), None);
        assert_eq!(Panel::Inventory.label(), "Inventory");
    }
}

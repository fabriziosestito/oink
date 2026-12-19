//! The screens.
//!
//! Every screen is a description: the runtime decides how it reaches the
//! panel. The reading page is prose paginated by the SDK's own measure, with
//! the choices as rows under the last page, so a page never runs off the
//! bottom. The other screens are list pages built from `oink-ui::content`,
//! the same panels the terminal player shows.

use kobo_sdk::{
    BandAlign, Chrome, Context, DisplayMetrics, Glyph, RowLead, Screen, ScreenBuilder, SlotWidth,
    TilePicture, TileShape,
};

use crate::pages::{self, Block};
use crate::story::Story;
use crate::{App, Panel, View, DEMO_LABEL, SLOTS};

impl App {
    /// Build the screen for the current state and hand it to the runtime.
    pub fn show(&mut self, context: &mut Context) {
        if matches!(self.view, View::Dice) {
            self.prepare_dice(context);
        }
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
            View::Item(_) => self.item_screen(context),
            View::Dice => self.dice_screen(context),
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
        let pages = reading_pages(self, context, story);
        let page = story.page.min(pages.len().saturating_sub(1));
        let current = pages.get(page).cloned().unwrap_or_default();
        reading_builder(self, story, &current, (page, pages.len())).build()
    }

    fn ending_screen(&self, context: &Context, story: &Story) -> Screen {
        let metrics = context.metrics();
        let pages = ending_pages(metrics, story);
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
        // Keep the page controls on the last page too: a touch-only reader
        // must be able to read earlier ending text again.
        if pages.len() > 1 {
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
        if panel == Panel::Inventory {
            return self.inventory_screen(context, story);
        }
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

    /// The dice of one check: a grid of one picture per die, then the total
    /// and the outcome.
    ///
    /// A measured grid keeps the largest supported pool of ten dice and the
    /// result on one screen. A vertical run of picture blocks did not: ten of
    /// them put the total and the Continue control off a Clara panel.
    fn dice_screen(&self, context: &Context) -> Screen {
        let Some(check) = self.story.as_ref().and_then(|story| story.dice_check()) else {
            return ScreenBuilder::new("dice")
                .top_bar("Check")
                .empty_state("No check to show.")
                .build();
        };
        let ability = ability_label(&check.ability);
        let mut builder = ScreenBuilder::new("dice")
            .top_bar(&ability)
            .heading(&ability)
            .reading(false);
        let faces: Vec<String> = check
            .dice
            .as_ref()
            .map(|roll| {
                roll.dice
                    .iter()
                    .zip(roll.kept.iter())
                    .map(|(face, kept)| {
                        if *kept {
                            face.to_string()
                        } else {
                            format!("{face} dropped")
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        // A grid of ten dice is taller than a Clara panel, so the overlay
        // pages the roll. Four dice fit the panel with the total and the
        // Continue control; the last page holds the rest.
        let total_pages = self.dice_pictures.len().div_ceil(DICE_PER_PAGE).max(1);
        let page = self.dice_page.min(total_pages - 1);
        let start = page * DICE_PER_PAGE;
        let end = (start + DICE_PER_PAGE).min(self.dice_pictures.len());
        let tiles: Vec<(String, String, Glyph, Option<TilePicture>)> = self.dice_pictures
            [start..end]
            .iter()
            .enumerate()
            .map(|(offset, picture)| {
                let index = start + offset;
                let label = faces
                    .get(index)
                    .cloned()
                    .unwrap_or_else(|| format!("Die {}", index + 1));
                (format!("die.{index}"), label, Glyph::Dice, Some(*picture))
            })
            .collect();
        if !tiles.is_empty() {
            // Square rather than Card: only the card shape draws an ink
            // outline, and the face photo leaves most of a cell empty, so the
            // outline would read as an empty box around every die.
            builder = builder.picture_tiles(TileShape::Square, tiles);
        }
        if total_pages > 1 {
            builder = builder
                .page_turns("dice-page-back", "dice-page-next")
                .page_position(
                    u16::try_from(page + 1).unwrap_or(u16::MAX),
                    u16::try_from(total_pages).unwrap_or(u16::MAX),
                );
        }
        if let Some(roll) = &check.dice {
            let faces: Vec<String> = roll
                .dice
                .iter()
                .zip(roll.kept.iter())
                .map(|(face, kept)| {
                    if *kept {
                        face.to_string()
                    } else {
                        format!("{face} dropped")
                    }
                })
                .collect();
            builder = builder.text(format!("{} · total {}", faces.join(" + "), roll.total));
        }
        // The outcome word is marked as on the reading page, so a roll reads
        // the same in the overlay and in the prose.
        let lead = format!("{} against {}: ", check.score, check.target);
        let outcome = ability_outcome(&check.outcome);
        let result = Block::styled(&[
            (&lead, kobo_sdk::TextPresentation::default()),
            (&outcome, crate::story::outcome_presentation(&check.outcome)),
        ]);
        builder = builder
            .rich_text(&result.text, result.spans, Block::presentation())
            .primary_button("dice-next", "Continue");
        let _ = context;
        builder.build()
    }

    /// The inventory as rows, because a row opens the item's page.
    ///
    /// The rows are paginated like the library, because the runtime stops
    /// drawing rows at the bottom of the panel and an item past that point
    /// could never be opened.
    fn inventory_screen(&self, context: &Context, story: &Story) -> Screen {
        let rows = inventory_rows(story);
        let pages = inventory_pages(context, story);
        let page = self.panel_page.min(pages.len().saturating_sub(1));
        let shown: Vec<(String, String, String, RowLead)> = pages
            .get(page)
            .map(|indices| {
                indices
                    .iter()
                    .filter_map(|index| rows.get(*index).cloned())
                    .collect()
            })
            .unwrap_or_default();
        let mut builder = ScreenBuilder::new("inventory")
            .top_bar("Inventory")
            .heading("Inventory")
            .owns_back(true);
        if rows.is_empty() {
            builder = builder.empty_state("Nothing is carried.");
        } else {
            builder = builder.rows(shown);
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

    /// One carried item, with its picture and what the rulebook says about it.
    fn item_screen(&self, context: &Context) -> Screen {
        let View::Item(id) = &self.view else {
            return ScreenBuilder::new("item")
                .top_bar("Item")
                .empty_state("No item is open.")
                .build();
        };
        let Some(story) = &self.story else {
            return ScreenBuilder::new("item")
                .top_bar("Item")
                .empty_state("No bundle is open.")
                .build();
        };
        let Some(item) = story.item_detail(id) else {
            return ScreenBuilder::new("item")
                .top_bar("Item")
                .empty_state("That item is not in the rulebook.")
                .build();
        };
        let mut builder = ScreenBuilder::new("item")
            .top_bar(&item.name)
            .heading(&item.name)
            .owns_back(true);
        if let Some(picture) = self.item_pictures.get(id) {
            builder = builder.picture(*picture, picture_mm(context.metrics(), picture));
        }
        let mut facts = Vec::new();
        if item.count > 1 {
            facts.push(("Carried", item.count.to_string()));
        }
        if item.weight > 0 {
            facts.push(("Weight", item.weight.to_string()));
        }
        facts.push((
            "Consumable",
            if item.consumable { "Yes" } else { "No" }.to_owned(),
        ));
        if !item.tags.is_empty() {
            facts.push(("Tags", item.tags.join(", ")));
        }
        builder = builder.facts(facts);
        if let Some(description) = &item.description {
            builder = builder.text(description.clone());
        }
        let _ = context;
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
/// How many dice the overlay shows on one page.
///
/// Ten dice in one grid is taller than a Clara panel, so the overlay pages
/// the roll. Four dice fit the panel with the total and the Continue control.
pub const DICE_PER_PAGE: usize = 4;
/// The tallest an item picture may be, in tenths of a millimetre.
pub const ITEM_TENTHS_MM: i32 = 400;

/// How tall a prepared picture is on this panel, in whole millimetres.
///
/// The picture node is given a maximum height; the layout reserves that whole
/// maximum even when the picture drawn inside it is smaller, which leaves a
/// page with a band of white paper under the art and the first paragraph
/// pushed to the next page. Handing over the picture's own height keeps the
/// measurement and the drawing the same size.
pub fn picture_mm(metrics: DisplayMetrics, picture: &TilePicture) -> u16 {
    let width = metrics.width.max(1);
    let tenths =
        i64::from(picture.source.1) * i64::from(metrics.width_tenth_mm()) / i64::from(width);
    let mm = (tenths / 10).clamp(1, i64::from(IMAGE_MM));
    u16::try_from(mm).unwrap_or(IMAGE_MM)
}
/// The same height in tenths of a millimetre, for the metrics.
pub const IMAGE_TENTHS_MM: i32 = IMAGE_MM as i32 * 10;

/// The smallest a scene picture shrinks to, in whole millimetres, before the
/// scene is split into pages instead.
pub const MIN_IMAGE_MM: u16 = 25;
/// The heading level of a dialog speaker's name: a title over the speech,
/// smaller than a screen heading.
const SPEAKER_LEVEL: u8 = 3;
/// How close, in pixels, the search for a split page's room gets before it
/// stops.
const ROOM_STEP: i32 = 8;
/// How much smaller each try at a one-page scene draws the picture.
const IMAGE_STEP_MM: u16 = 5;

/// One page of the reading screen: prose, choice rows, or both.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReadingPage {
    /// The height of the scene picture over this page, when it has one.
    pub picture_mm: Option<u16>,
    /// The speaker of a dialog, named over the first page.
    pub speaker: Option<String>,
    pub blocks: Vec<Block>,
    pub rows: Vec<(String, String, String, RowLead)>,
}

/// The reading screen for one page: the sheet values, the picture, the
/// prose, and the choices.
///
/// The pagination checks its pages with this same builder, so a page that is
/// said to fit is the page the reader sees.
pub fn reading_builder(
    app: &App,
    story: &Story,
    page: &ReadingPage,
    (index, count): (usize, usize),
) -> ScreenBuilder {
    let mut builder = ScreenBuilder::new("reading")
        .top_bar(app.title_line(story))
        .reading(true)
        .owns_back(true);
    if !story.buttons().is_empty() {
        // A bar of five destinations does not fit a Clara panel: the
        // runtime keeps three and reports the rest as truncated. One
        // action opens the fixed pages instead, in their configured
        // order, and every one of them stays reachable.
        builder = builder.top_bar_action("panels", "Panels");
    }
    builder = stat_bar(builder, &story.header());
    if let (Some(mm), Some(picture)) = (page.picture_mm, app.picture()) {
        builder = builder.picture(*picture, mm);
    }
    if let Some(name) = &page.speaker {
        builder = builder.heading_at_level(SPEAKER_LEVEL, name.clone());
    }
    for block in &page.blocks {
        builder = builder.rich_text(&block.text, block.spans.clone(), Block::presentation());
    }
    if !page.rows.is_empty() {
        builder = builder.rows(page.rows.clone());
    }
    if count > 1 {
        builder = builder.page_turns("page-back", "page-next").page_position(
            u16::try_from(index + 1).unwrap_or(u16::MAX),
            u16::try_from(count).unwrap_or(u16::MAX),
        );
    }
    if let Some((level, message)) = &app.notice {
        builder = builder.banner(*level, message);
    }
    builder
}

/// The sheet values as a bar of columns, a label over each value, ruled off
/// from the prose under it.
fn stat_bar(builder: ScreenBuilder, values: &[oink_ui::content::BarValue]) -> ScreenBuilder {
    if values.is_empty() {
        return builder;
    }
    builder
        .band(
            BandAlign::Top,
            values.iter().map(|value| {
                (SlotWidth::Fill, move |slot: ScreenBuilder| {
                    slot.secondary(value.label.clone())
                        .text(value.value.clone())
                })
            }),
        )
        .divider()
}

/// The pages of the current reading screen.
///
/// One function builds them, so the page count the app keeps and the page it
/// draws can never disagree.
///
/// A scene stays on one page when it can: the picture shrinks, a step at a
/// time down to [`MIN_IMAGE_MM`], before the choices are sent to a page of
/// their own. Each try is the real screen, checked by the runtime's layout,
/// because the pieces measured apart do not add up to the page drawn.
pub fn reading_pages(app: &App, context: &Context, story: &Story) -> Vec<ReadingPage> {
    let key = reading_key(app, story);
    if let Some((cached, pages)) = app.reading_cache.borrow().as_ref() {
        if *cached == key {
            return pages.clone();
        }
    }
    let pages = fit_reading_pages(app, context, story);
    *app.reading_cache.borrow_mut() = Some((key, pages.clone()));
    pages
}

/// A key of everything the reading pages depend on: the scene's words and
/// choices, the sheet values, the speaker, the picture, and the notice.
fn reading_key(app: &App, story: &Story) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    format!("{:?}", story.blocks).hash(&mut hasher);
    story.choice_texts().hash(&mut hasher);
    format!("{:?}", story.header()).hash(&mut hasher);
    story.speaker_name().hash(&mut hasher);
    story.scene.mode.hash(&mut hasher);
    story.scene.alt.hash(&mut hasher);
    format!("{:?}", app.picture()).hash(&mut hasher);
    format!("{:?}", app.notice).hash(&mut hasher);
    hasher.finish()
}

/// The reading pages, fitted to the panel. See [`reading_pages`].
fn fit_reading_pages(app: &App, context: &Context, story: &Story) -> Vec<ReadingPage> {
    let metrics = context.metrics();
    let rows = choice_rows(&story.choice_texts());
    let mut blocks = story.blocks.clone();
    let full_mm = app.picture().map(|picture| picture_mm(metrics, picture));
    // A scene with a picture the player cannot show keeps its words: the
    // `# alt:` text stands where the picture would be. Only an image
    // layout has a picture, so only it has alt text.
    if full_mm.is_none() && story.scene.mode == "image" {
        if let Some(alt) = &story.scene.alt {
            blocks.insert(0, Block::plain(format!("[ {alt} ]")));
        }
    }

    let sizes: Vec<Option<u16>> = match full_mm {
        Some(full) => {
            let mut sizes = vec![Some(full)];
            let mut mm = full;
            while mm > MIN_IMAGE_MM {
                mm = mm.saturating_sub(IMAGE_STEP_MM).max(MIN_IMAGE_MM);
                sizes.push(Some(mm));
            }
            sizes
        }
        None => vec![None],
    };
    for picture_mm in sizes {
        let page = ReadingPage {
            picture_mm,
            speaker: story.speaker_name().map(str::to_owned),
            blocks: blocks.clone(),
            rows: rows.clone(),
        };
        if reading_builder(app, story, &page, (0, 1))
            .build()
            .validate(&metrics)
            .is_empty()
        {
            return vec![page];
        }
    }
    // The paginator measures a page shorter than the runtime draws it, so
    // split pages leave paper unused. Give it more room, a search at a time,
    // and keep the most room whose every page the runtime still fits.
    let fits = |pages: &[ReadingPage]| {
        pages.iter().enumerate().all(|(index, page)| {
            reading_builder(app, story, page, (index, pages.len()))
                .build()
                .validate(&metrics)
                .is_empty()
        })
    };
    let split = |room: i32| split_pages(app, metrics, story, &blocks, &rows, full_mm, room);
    let mut best = split(0);
    let (mut fitting, mut failing) = (0, metrics.height / 3);
    while failing - fitting > ROOM_STEP {
        let room = (fitting + failing) / 2;
        let pages = split(room);
        if fits(&pages) {
            fitting = room;
            best = pages;
        } else {
            failing = room;
        }
    }
    best
}

/// The pages of a scene too long for one page.
///
/// The picture takes its room off the first page. The choices share the last
/// prose page when they fit and take pages of their own when they do not,
/// because the runtime stops drawing rows at the bottom of the panel.
///
/// `room` is height given back to every page, past what the paginator's own
/// measure allows.
fn split_pages(
    app: &App,
    metrics: DisplayMetrics,
    story: &Story,
    blocks: &[Block],
    rows: &[(String, String, String, RowLead)],
    full_mm: Option<u16>,
    room: i32,
) -> Vec<ReadingPage> {
    let bar = block_height(
        metrics,
        &stat_bar(ScreenBuilder::new("measure"), &story.header()).build(),
    ) - room;
    let speaker = story.speaker_name().map(str::to_owned);
    // The first page gives room to what stands over its prose: the picture
    // and the speaker's name, measured together as they are drawn.
    let mut over = ScreenBuilder::new("measure");
    if let (Some(mm), Some(picture)) = (full_mm, app.picture()) {
        over = over.picture(*picture, mm);
    }
    if let Some(name) = &speaker {
        over = over.heading_at_level(SPEAKER_LEVEL, name.clone());
    }
    let first_page = block_height(metrics, &over.build());
    let with_picture = |mut pages: Vec<ReadingPage>| {
        if let Some(first) = pages.first_mut() {
            first.picture_mm = full_mm;
            first.speaker = speaker.clone();
        }
        pages
    };
    let prose = pages::paginate(metrics, blocks, true, first_page, bar);
    if rows.is_empty() {
        return with_picture(
            prose
                .into_iter()
                .map(|blocks| ReadingPage {
                    blocks,
                    ..ReadingPage::default()
                })
                .collect(),
        );
    }

    let page_rows = |indices: &[usize]| -> Vec<(String, String, String, RowLead)> {
        indices
            .iter()
            .filter_map(|index| rows.get(*index).cloned())
            .collect()
    };
    // The choices fill a page of their own one row at a time, each try the
    // real screen with its page controls, so a page never hides its last row.
    let fits = |indices: &[usize]| {
        let page = ReadingPage {
            rows: page_rows(indices),
            ..ReadingPage::default()
        };
        reading_builder(app, story, &page, (1, 2))
            .build()
            .validate(&metrics)
            .is_empty()
    };
    let mut choice_pages: Vec<Vec<usize>> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    for index in 0..rows.len() {
        current.push(index);
        if current.len() > 1 && !fits(&current) {
            current.pop();
            choice_pages.push(std::mem::take(&mut current));
            current.push(index);
        }
    }
    choice_pages.push(current);
    let first_rows = page_rows(&choice_pages[0]);
    let reserve = bar
        + block_height(
            metrics,
            &ScreenBuilder::new("measure")
                .reading(true)
                .rows(first_rows.clone())
                .build(),
        );

    // Only the last prose page pays for the choices, and when the initial
    // pagination produced one page that page also carries the picture, so the
    // reflow keeps the picture's room.
    let mut pages = prose;
    if let Some(last) = pages.pop() {
        let picture_room = if pages.is_empty() { first_page } else { 0 };
        let mut tail = pages::paginate(metrics, &last, true, picture_room, reserve);
        if tail.is_empty() {
            pages.push(last);
        } else {
            pages.append(&mut tail);
        }
    }
    let mut out: Vec<ReadingPage> = pages
        .into_iter()
        .map(|blocks| ReadingPage {
            blocks,
            ..ReadingPage::default()
        })
        .collect();
    if out.is_empty() {
        out.push(ReadingPage::default());
    }
    if let Some(last) = out.last_mut() {
        last.rows = first_rows;
    }
    for indices in choice_pages.iter().skip(1) {
        out.push(ReadingPage {
            rows: page_rows(indices),
            ..ReadingPage::default()
        });
    }
    with_picture(out)
}

/// The ending pages.
///
/// One function builds them, so the page count the app keeps and the page it
/// draws can never disagree.
///
/// The runtime draws the Back control, but the reservation is measured here
/// with the same button, so the counted pages match the drawn pages.
pub fn ending_pages(metrics: DisplayMetrics, story: &Story) -> Vec<Vec<Block>> {
    let reserve = block_height(
        metrics,
        &ScreenBuilder::new("measure")
            .primary_button("to-library", "Back to the library")
            .build(),
    );
    let mut blocks = story.blocks.clone();
    blocks.push(Block::plain(crate::story::THE_END_LINE));
    pages::paginate(metrics, &blocks, true, 0, reserve)
}

/// The inventory rows.
pub fn inventory_rows(story: &Story) -> Vec<(String, String, String, RowLead)> {
    let ids = story.item_ids();
    let mut rows: Vec<(String, String, String, RowLead)> = Vec::new();
    for id in &ids {
        let Some(item) = story.item_detail(id) else {
            continue;
        };
        let mut summary = String::new();
        if item.count > 1 {
            summary.push_str(&format!("x{} ", item.count));
        }
        if item.weight > 0 {
            summary.push_str(&format!("{} weight", item.weight));
        }
        rows.push((
            format!("item.{id}"),
            item.name,
            summary.trim_end().to_owned(),
            RowLead::Icon(Glyph::Note),
        ));
    }
    rows
}

/// The pages of the inventory rows, as indices into [`inventory_rows`].
pub fn inventory_pages(context: &Context, story: &Story) -> Vec<Vec<usize>> {
    let rows = inventory_rows(story);
    let pairs: Vec<(&str, &str)> = rows
        .iter()
        .map(|(_, title, summary, _)| (title.as_str(), summary.as_str()))
        .collect();
    context.paginate_rows(&pairs, true)
}

/// A rulebook id as a label: `know_streetwise` reads as "Know Streetwise".
pub fn ability_label(id: &str) -> String {
    let mut label = String::with_capacity(id.len());
    let mut capitalise = true;
    for character in id.chars() {
        if character == '_' || character == '-' {
            label.push(' ');
            capitalise = true;
        } else if capitalise {
            for upper in character.to_uppercase() {
                label.push(upper);
            }
            capitalise = false;
        } else {
            label.push(character);
        }
    }
    label
}

/// An outcome id as words.
pub fn ability_outcome(id: &str) -> String {
    id.replace('_', " ")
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
    use kobo_sdk::{
        action_id, AppRunner, Command, PictureHandle, Screen, ScreenBuilder, TilePicture,
        CLARA_BW_METRICS,
    };
    use oink_bundle::Archive;
    use oink_core::markup::{Emphasis, Run};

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

    /// The longest plain text whose block fits in `room` pixels.
    fn text_fitting(metrics: DisplayMetrics, room: i32) -> String {
        let mut words = 1;
        loop {
            let text = "word ".repeat(words);
            let height = block_height(
                metrics,
                &ScreenBuilder::new("measure")
                    .rich_text(&text, Vec::new(), Block::presentation())
                    .build(),
            );
            if height > room {
                return "word ".repeat(words - 1);
            }
            words += 1;
        }
    }

    #[test]
    fn a_reflowed_first_page_keeps_the_picture_room() {
        // A scene whose picture and prose just fit before the choices are
        // added. When the choices take their room, the prose must move to a
        // second page instead of drawing over the picture's space.
        let metrics = CLARA_BW_METRICS;
        let picture = TilePicture::new(PictureHandle(1), 600, 400);
        let picture_mm = picture_mm(metrics, &picture);
        let picture_room = block_height(
            metrics,
            &ScreenBuilder::new("measure")
                .picture(picture, picture_mm)
                .build(),
        );
        let room = pages::area(metrics, true, 0).height;
        let text = text_fitting(metrics, room - picture_room);
        assert!(!text.is_empty(), "the test text has words");

        let mut story = crate::story::Story::open(
            Archive::decode(include_str!("../assets/high-pass.oink")).expect("the demo archive"),
            "demo",
            Some(7),
        )
        .expect("the demo opens");
        story.scene.mode = "image".to_owned();
        story.scene.image = Some("art/pass.png".to_owned());
        story.blocks = vec![Block::plain(text.clone())];
        story.scene.choices = vec![vec![oink_core::markup::Run {
            text: "Take the pass".to_owned(),
            emphasis: oink_core::markup::Emphasis::default(),
        }]];

        let mut app = App {
            story: Some(story),
            ..App::default()
        };
        app.pictures.insert("art/pass.png".to_owned(), picture);
        let runner = AppRunner::new(App::default());
        let context = runner.context();

        let pages = reading_pages(&app, &context, app.story.as_ref().unwrap());
        assert_eq!(pages.len(), 2, "the choices push the prose to a new page");

        let first = &pages[0].blocks;
        let first_room = room - picture_room;
        let first_height = block_height(
            metrics,
            &ScreenBuilder::new("measure")
                .rich_text(
                    &first[0].text,
                    first[0].spans.clone(),
                    Block::presentation(),
                )
                .build(),
        );
        assert!(
            first_height <= first_room,
            "the first page runs {first_height} pixels into {first_room}"
        );

        // A page break can fall between two words, so compare the visible
        // characters and not the boundary whitespace.
        let paginated: String = pages
            .iter()
            .flat_map(|page| page.blocks.iter().map(|block| block.text.as_str()))
            .collect::<String>();
        let letters = |text: &str| text.chars().filter(|c| !c.is_whitespace()).count();
        assert_eq!(letters(&paginated), letters(&text), "no prose is lost");
    }

    #[test]
    fn many_choices_take_their_own_pages() {
        let mut story = crate::story::Story::open(
            Archive::decode(include_str!("../assets/high-pass.oink")).expect("the demo archive"),
            "demo",
            Some(7),
        )
        .expect("the demo opens");
        story.scene.choices = (0..40)
            .map(|index| {
                vec![Run {
                    text: format!("Choice {index} needs a sentence of its own to fill the row"),
                    emphasis: Emphasis::default(),
                }]
            })
            .collect();
        story.blocks = vec![Block::plain("A short scene.")];
        let app = App {
            view: crate::View::Reading,
            story: Some(story),
            ..App::default()
        };
        let mut runner = AppRunner::new(app);
        let pages = reading_pages(
            runner.app(),
            &runner.context(),
            runner.app().story.as_ref().unwrap(),
        );
        assert!(pages.len() > 2, "the choices take pages of their own");

        let actions: Vec<&str> = pages
            .iter()
            .flat_map(|page| page.rows.iter().map(|(action, _, _, _)| action.as_str()))
            .collect();
        assert_eq!(actions.len(), 40, "every choice has one row");
        assert_eq!(actions.first().copied(), Some("choice.0"));
        assert_eq!(actions.last().copied(), Some("choice.39"));
        assert!(
            pages.iter().skip(1).all(|page| page.blocks.is_empty()),
            "later pages carry choices only"
        );

        // Every choice page must fit the panel and be reachable.
        let mut commands = runner.start();
        for page in 0..pages.len() {
            let screen = screen_from(&commands);
            let issues = screen.validate(&CLARA_BW_METRICS);
            assert!(issues.is_empty(), "choice page {page} fits: {issues:?}");
            if page + 1 < pages.len() {
                commands = runner.action(action_id("page-next"));
            }
        }
        assert_eq!(runner.app().story.as_ref().unwrap().page, pages.len() - 1);
    }

    fn screen_from(commands: &[Command]) -> Screen {
        commands
            .iter()
            .rev()
            .find_map(|command| match command {
                Command::SetScreen(screen) => Some(screen.clone()),
                _ => None,
            })
            .expect("a screen was set")
    }
}

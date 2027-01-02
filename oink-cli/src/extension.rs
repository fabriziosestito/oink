//! Shows and tries the page of an extension without a player, for the author of
//! its script.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::io::Write;
use std::path::Path;

use oink_bundle::{game, Archive, Bundle};
use oink_core::extension::{Entry, Piece};
use oink_core::{Component, Engine, EngineError, Event, PageMap};
use oink_ui::config::UiConfig;
use oink_ui::page_map;

/// A random walk starts again after this many actions.
const WALK: usize = 60;

pub struct Options {
    /// The extension whose page opens. Without one, the page that the story
    /// opened shows.
    pub id: Option<String>,
    pub seed: u64,
    /// Story picks before the page opens, as 0-based indexes.
    pub choices: Vec<usize>,
    pub actions: Vec<String>,
    /// The number of random actions to try after `actions`.
    pub explore: usize,
}

pub fn run(dir: &Path, options: Options, out: &mut dyn Write) -> Result<(), Box<dyn Error>> {
    let bundle = Bundle::open(dir)?;
    let mut session = Session {
        engine: game::load(&bundle, Some(options.seed))?,
        ui: UiConfig::from_config(&bundle.config)?,
        id: options.id,
        map: None,
        packed: Archive::pack(dir)?.images.into_keys().collect(),
        missing: BTreeSet::new(),
    };
    let event = session.engine.start()?;
    session.follow(&event);
    let opening = Opening {
        save: session.engine.snapshot()?,
        map: session.map.clone(),
        choices: options.choices,
        actions: options.actions,
    };
    session.open(&opening, options.seed)?;
    session.show(out)?;
    for action in &opening.actions {
        writeln!(out, "\n> {action}")?;
        session.send(action)?;
        session.show(out)?;
    }
    if options.explore > 0 {
        session.explore(&opening, options.explore, options.seed, out)?;
    }
    if session.missing.is_empty() {
        return Ok(());
    }
    let names: Vec<&str> = session.missing.iter().map(String::as_str).collect();
    Err(format!(
        "`oink pack` leaves out pictures of the page: {}. Add them to `pictures` of the extension",
        names.join(", ")
    )
    .into())
}

/// What leads from the start of the story to the page.
struct Opening {
    save: String,
    map: Option<String>,
    choices: Vec<usize>,
    actions: Vec<String>,
}

struct Session {
    engine: Engine,
    ui: UiConfig,
    id: Option<String>,
    map: Option<String>,
    packed: BTreeSet<String>,
    /// The pictures of the pages seen so far that no archive would hold.
    missing: BTreeSet<String>,
}

impl Session {
    fn follow(&mut self, event: &Event) {
        if let Event::Scene { map: Some(map), .. } = event {
            self.map = Some(map.clone());
        }
    }

    /// Returns to the start of the story and plays the picks with new dice.
    fn open(&mut self, opening: &Opening, seed: u64) -> Result<(), EngineError> {
        self.engine.restore(&opening.save)?;
        self.engine.set_seed(seed);
        self.map.clone_from(&opening.map);
        for &pick in &opening.choices {
            let event = self.engine.choose(pick)?;
            self.follow(&event);
        }
        Ok(())
    }

    fn page_map(&self) -> Option<PageMap> {
        let id = self.map.as_deref()?;
        Some(page_map(&self.ui.maps, id, &self.engine.map_marks()))
    }

    /// The open page, or nothing when the story opened none or its extension
    /// has ended.
    fn page(&mut self) -> Result<Option<Component>, EngineError> {
        let page = match &self.id {
            Some(id) => Some(self.engine.extension_page(id, self.page_map().as_ref())?),
            None => match self.engine.last_event() {
                Some(Event::Extension { page, .. }) => Some(page.clone()),
                _ => None,
            },
        };
        if let Some(page) = &page {
            let mut names = Vec::new();
            pictures(page, &mut names);
            self.missing
                .extend(names.into_iter().filter(|name| !self.packed.contains(name)));
        }
        Ok(page)
    }

    fn send(&mut self, action: &str) -> Result<(), EngineError> {
        let map = self.page_map();
        match &self.id {
            Some(id) => self.engine.extension_input(id, map.as_ref(), action),
            None => {
                let event = self.engine.play_extension(action)?;
                self.follow(&event);
                Ok(())
            }
        }
    }

    fn saved(&self, field: &str) -> Result<serde_json::Value, Box<dyn Error>> {
        let save: serde_json::Value = serde_json::from_str(&self.engine.snapshot()?)?;
        Ok(save[field].clone())
    }

    fn show(&mut self, out: &mut dyn Write) -> Result<(), Box<dyn Error>> {
        let Some(page) = self.page()? else {
            let outcome = self.saved("extension_outcome")?;
            let Some(outcome) = outcome.as_str() else {
                return Err(
                    "the story has not opened an extension: name one, or reach it with `--choices`"
                        .into(),
                );
            };
            writeln!(out, "outcome: {outcome}")?;
            return Ok(());
        };
        print(&page, 0, out)?;
        for change in self.engine.take_changes() {
            writeln!(out, "change: {change:?}")?;
        }
        let running = self.saved("running")?;
        if let Some(id) = self.id.as_deref().or(running["id"].as_str()) {
            writeln!(out, "state: {}", self.saved("extensions")?[id])?;
        }
        Ok(())
    }

    /// Takes random actions in many walks. Each walk has the next seed, so a
    /// script that deals cards in `start` deals new ones. An error names the
    /// seed and the actions that lead to it.
    fn explore(
        &mut self,
        opening: &Opening,
        steps: usize,
        seed: u64,
        out: &mut dyn Write,
    ) -> Result<(), Box<dyn Error>> {
        let mut random = seed | 1;
        let mut left = steps;
        let mut walks = 0;
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut outcomes: BTreeMap<String, usize> = BTreeMap::new();
        while left > 0 {
            let seed = seed.wrapping_add(walks);
            walks += 1;
            // Each walk leaves out one action, so a button that ends the game at
            // once does not end every walk early.
            let at = next(&mut random) as usize % seen.len().max(1);
            let left_out = seen.iter().nth(at).cloned();
            let mut walk = opening.actions.clone();
            self.open(opening, seed)
                .map_err(|error| failed(seed, &[], &error))?;
            for (index, action) in opening.actions.iter().enumerate() {
                self.send(action)
                    .map_err(|error| failed(seed, &walk[..=index], &error))?;
            }
            for _ in 0..WALK {
                let page = self.page().map_err(|error| failed(seed, &walk, &error))?;
                if page.is_none() {
                    let outcome = self.saved("extension_outcome")?;
                    let outcome = outcome.as_str().unwrap_or("(not opened)").to_string();
                    *outcomes.entry(outcome).or_default() += 1;
                }
                let actions: Vec<&str> = page.iter().flat_map(Component::actions).collect();
                if left == 0 || actions.is_empty() {
                    break;
                }
                let mut offered: Vec<&str> = actions
                    .iter()
                    .copied()
                    .filter(|action| Some(*action) != left_out.as_deref())
                    .collect();
                if offered.is_empty() {
                    offered = actions;
                }
                let action = offered[next(&mut random) as usize % offered.len()].to_string();
                walk.push(action.clone());
                self.send(&action)
                    .map_err(|error| failed(seed, &walk, &error))?;
                seen.insert(action);
                left -= 1;
            }
            left = left.saturating_sub(1);
        }
        writeln!(
            out,
            "\nexplored {steps} steps in {walks} walks, with {} different actions",
            seen.len()
        )?;
        for (outcome, count) in outcomes {
            writeln!(out, "outcome {outcome}: {count}")?;
        }
        Ok(())
    }
}

fn failed(seed: u64, walk: &[String], error: &EngineError) -> String {
    format!(
        "{error}\nto repeat it: --seed {seed} --actions {}",
        walk.join(",")
    )
}

/// One step of xorshift, enough to choose actions.
fn next(random: &mut u64) -> u64 {
    *random ^= *random << 13;
    *random ^= *random >> 7;
    *random ^= *random << 17;
    *random >> 16
}

fn pictures(component: &Component, names: &mut Vec<String>) {
    match component {
        Component::Picture { image, .. } => names.push(image.clone()),
        Component::Board { pieces, .. } => {
            names.extend(pieces.iter().filter_map(|piece| piece.image.clone()));
        }
        Component::Row { children } | Component::Column { children } => {
            for child in children {
                pictures(child, names);
            }
        }
        _ => {}
    }
}

fn print(component: &Component, depth: usize, out: &mut dyn Write) -> std::io::Result<()> {
    let pad = "  ".repeat(depth);
    match component {
        Component::Heading { text } => writeln!(out, "{pad}heading {text:?}"),
        Component::Text { text, dim } => {
            writeln!(out, "{pad}text {text:?}{}", if *dim { " dim" } else { "" })
        }
        Component::Button { label, action } => writeln!(out, "{pad}button {label:?} -> {action}"),
        Component::Bar { label, value, max } => writeln!(out, "{pad}bar {label:?} {value}/{max}"),
        Component::Picture { image, alt } => writeln!(out, "{pad}picture {image} {alt:?}"),
        Component::List { entries } => {
            writeln!(out, "{pad}list")?;
            entries
                .iter()
                .try_for_each(|entry| writeln!(out, "{pad}  {}", entry_line(entry)))
        }
        Component::Board {
            columns,
            rows,
            pieces,
        } => {
            writeln!(out, "{pad}board {columns}x{rows}")?;
            pieces
                .iter()
                .try_for_each(|piece| writeln!(out, "{pad}  {}", piece_line(piece)))
        }
        Component::Row { children } | Component::Column { children } => {
            let name = if matches!(component, Component::Row { .. }) {
                "row"
            } else {
                "column"
            };
            writeln!(out, "{pad}{name}")?;
            children
                .iter()
                .try_for_each(|child| print(child, depth + 1, out))
        }
    }
}

fn entry_line(entry: &Entry) -> String {
    let mut line = format!("{:?}", entry.label);
    if !entry.detail.is_empty() {
        line.push_str(&format!(" {:?}", entry.detail));
    }
    mark(&mut line, entry.selected, false, entry.action.as_deref());
    line
}

fn piece_line(piece: &Piece) -> String {
    let mut line = format!(
        "{},{} {}x{} {:?}",
        piece.x, piece.y, piece.width, piece.height, piece.label
    );
    if let Some(image) = &piece.image {
        line.push_str(&format!(" {image}"));
    }
    mark(
        &mut line,
        piece.selected,
        piece.dim,
        piece.action.as_deref(),
    );
    line
}

fn mark(line: &mut String, selected: bool, dim: bool, action: Option<&str>) {
    if selected {
        line.push_str(" selected");
    }
    if dim {
        line.push_str(" dim");
    }
    if let Some(action) = action {
        line.push_str(&format!(" -> {action}"));
    }
}

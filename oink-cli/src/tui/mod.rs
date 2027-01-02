//! The full-screen player: a book page in the terminal, drawn with ratatui.
//! The prose sits in a centered column with the checks and notices under
//! it, the choices stay pinned below, and a status bar shows the character.

mod app;
mod dice;
mod extension;
mod faces;
mod map;
mod text;
mod theme;
mod view;

use std::collections::HashMap;
use std::error::Error;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use image::DynamicImage;
use oink_core::Engine;
use oink_ui::{UiConfig, View};
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event as TermEvent, KeyCode, KeyEvent,
    KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::layout::Position;
use ratatui::DefaultTerminal;

use crate::picture::{Art, Images, Painter, Picture};
use crate::saves::Saves;
use app::{Action, App, Presentation, Screen};
use oink_bundle::{game, Bundle, THE_END};
use theme::{Marks, Theme};
use view::ComposedArt;

/// Rows one notch of the mouse wheel scrolls.
const WHEEL_ROWS: u16 = 3;

/// How often the loop wakes while a picture is still decoding, so the
/// picture shows as soon as it lands.
const LOAD_POLL: Duration = Duration::from_millis(10);

/// How long the loop waits for input when nothing is loading. The wait ends
/// at the next event anyway; the timeout only bounds the idle wake-up.
const IDLE_POLL: Duration = Duration::from_secs(1);

/// Play `bundle` full screen and leave the terminal as it was. After an
/// ending, the house line stays on the terminal. With `debug` the player
/// reveals check calculations and internal state changes on hover.
pub fn run(
    bundle: &Bundle,
    seed: Option<u64>,
    images: Images,
    debug: bool,
) -> Result<(), Box<dyn Error>> {
    let engine = game::load(bundle, seed)?;
    let ui = UiConfig::from_config(&bundle.config)?;
    ui.validate(&engine.data.rulebook)?;
    // The title screen opens whenever the bundle ships a cover, with or
    // without a picture above it. The picture decodes here, before the
    // player opens, so a broken file warns on stderr.
    let picture = load_cover(bundle);
    let theme = Theme {
        marks: Marks::detect(|name| std::env::var(name).ok()),
        ..Theme::new()
    };

    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = execute!(io::stdout(), DisableMouseCapture);
        hook(info);
    }));
    let mut terminal = ratatui::init();
    let options = PlayerOptions { images, debug };
    let result = play(&mut terminal, bundle, engine, ui, picture, options, &theme);
    ratatui::restore();
    drop(terminal);

    if result? {
        println!("{THE_END}");
    }
    Ok(())
}

/// How the full-screen player draws pictures and what it reveals.
struct PlayerOptions {
    images: Images,
    debug: bool,
}

/// The event loop. Returns whether the story reached an ending.
fn play(
    terminal: &mut DefaultTerminal,
    bundle: &Bundle,
    engine: Engine,
    ui: UiConfig,
    cover_image: Option<DynamicImage>,
    options: PlayerOptions,
    theme: &Theme,
) -> Result<bool, Box<dyn Error>> {
    let _mouse = MouseCapture::enable()?;
    let painter = Painter::probe(options.images);
    // A graphics protocol draws the decoded cover; in text mode the title
    // screen draws alone. The title screen opens whenever the bundle ships
    // a cover, with or without a picture above it.
    let mut cover = match painter.graphics() {
        true => cover_image.map(|picture| painter.view(picture)),
        false => None,
    };
    let mut composed = ComposedArt::new(&bundle.dir, &painter);
    let saves = Saves::beside(&bundle.dir, crate::saves::SAVE_SLOTS);
    let presentation = Presentation {
        top_bar: ui.top_bar,
        bottom_bar: ui.bottom_bar,
        characters: ui.characters,
        maps: ui.maps,
        pages: ui.pages,
        marks: theme.marks,
    };
    let mut app = App::new(
        engine,
        bundle.cover().is_some(),
        presentation,
        saves,
        options.debug,
    )?;
    // The dialog portraits and the scene and item pictures decode on worker
    // threads, keyed by their path in the bundle. The page reserves the room
    // of a picture that is still loading and draws it when it lands, so no
    // scene waits for a file.
    let mut portraits = Loader::new(&bundle.dir, painter.clone());
    let mut scenes = Loader::new(&bundle.dir, painter.clone());
    let mut dirty = true;
    while !app.quit {
        // A picture that finished decoding marks the frame dirty, and a
        // broken file warns in the status bar.
        let portraits_loaded = portraits.poll();
        let scenes_loaded = scenes.poll();
        let pages_loaded = composed.pages.poll();
        dirty |= portraits_loaded.changed || scenes_loaded.changed || pages_loaded.changed;
        for warning in portraits_loaded
            .warnings
            .into_iter()
            .chain(scenes_loaded.warnings)
            .chain(pages_loaded.warnings)
        {
            app.notice = Some(warning);
        }
        // Ask for the pictures of the page before drawing it, so the first
        // frame after a scene change already reserves their space.
        let portrait_key = app
            .portrait()
            .and_then(|id| app.portrait_path(id))
            .map(str::to_string);
        let image_key = app.image_path().map(str::to_string);
        if let Some(key) = &portrait_key {
            portraits.want(key);
        }
        if let Some(key) = &image_key {
            scenes.want(key);
        }
        if dirty {
            let portrait = portraits.art(portrait_key.as_deref());
            let image = scenes.art(image_key.as_deref());
            terminal.draw(|frame| {
                view::draw(
                    frame,
                    &mut app,
                    theme,
                    cover.as_mut(),
                    portrait,
                    image,
                    &mut composed,
                )
            })?;
            app.notice = None;
            dirty = false;
        }
        // Wait for the next event, waking up while a picture is still
        // decoding so it shows as soon as it can. Everything that queued up
        // meanwhile is handled before the next frame, so a burst of mouse
        // motion costs one draw, not one per move.
        let timeout = if portraits.pending() || scenes.pending() || composed.pages.pending() {
            LOAD_POLL
        } else {
            IDLE_POLL
        };
        if event::poll(timeout)? {
            dirty |= apply(&mut app, event::read()?)?;
            while event::poll(Duration::ZERO)? {
                dirty |= apply(&mut app, event::read()?)?;
            }
        }
    }
    Ok(app.screen == Screen::End)
}

/// Apply one terminal event and report whether it can change the screen. A
/// mouse move counts only when it moves a highlight or the debug hover:
/// the terminal reports every movement of the pointer, and a full frame
/// per report is what makes the player crawl.
fn apply(app: &mut App, event: TermEvent) -> Result<bool, Box<dyn Error>> {
    if matches!(event, TermEvent::Resize(_, _)) {
        // The new size must repaint, also when the viewport shrank under the
        // page and the scroll position has to change.
        return Ok(true);
    }
    match action(event) {
        Some(Action::Hover(position)) => {
            let before = highlight(app);
            app.update(Action::Hover(position))?;
            Ok(highlight(app) != before)
        }
        Some(action) => {
            app.update(action)?;
            Ok(true)
        }
        None => Ok(false),
    }
}

/// The state a mouse move can change while it only moves a highlight. The
/// hovered record and the pick row belong to it: entering, switching, or
/// leaving a record, and moving the combat pick highlight, must repaint,
/// or the debug tooltip and the highlighted row never show.
#[allow(clippy::type_complexity)]
fn highlight(
    app: &App,
) -> (
    Screen,
    usize,
    usize,
    usize,
    usize,
    Option<usize>,
    Option<String>,
) {
    (
        app.screen,
        app.selected,
        app.menu_selection,
        app.item_selection,
        app.pick_selection,
        app.hovered,
        app.shown_extension()
            .and_then(|view| view.focus().map(str::to_string)),
    )
}

/// A picture decoded on a worker thread, or the warning of a file that did
/// not read.
struct Decoded {
    key: String,
    picture: Option<Picture>,
    warning: Option<String>,
}

/// One picture of the player: still decoding, or decoded (or unreadable).
enum Entry {
    Loading,
    Ready(Option<Box<Picture>>),
}

/// The pictures of one kind, keyed by their path in the bundle. A path is
/// requested once; the first request starts a worker thread and every frame
/// after it draws the picture as soon as it lands.
struct Loader {
    dir: PathBuf,
    painter: Painter,
    sender: Sender<Decoded>,
    receiver: Receiver<Decoded>,
    entries: HashMap<String, Entry>,
}

impl Loader {
    fn new(dir: &Path, painter: Painter) -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            dir: dir.to_path_buf(),
            painter,
            sender,
            receiver,
            entries: HashMap::new(),
        }
    }

    /// Start decoding `key` unless the player already asked for it or draws
    /// no pictures at all.
    fn want(&mut self, key: &str) {
        self.want_copy(key, key);
    }

    /// Like `want`, for a picture that is on the page in more than one size.
    /// A terminal keeps one size for each picture, so each size has a key.
    fn want_copy(&mut self, key: &str, path: &str) {
        if !self.painter.graphics() || self.entries.contains_key(key) {
            return;
        }
        self.entries.insert(key.to_string(), Entry::Loading);
        let sender = self.sender.clone();
        let painter = self.painter.clone();
        let path = self.dir.join(path);
        let key = key.to_string();
        std::thread::spawn(move || {
            let message = match image::open(&path) {
                Ok(picture) => Decoded {
                    key,
                    picture: Some(painter.view(picture)),
                    warning: None,
                },
                Err(error) => Decoded {
                    key,
                    picture: None,
                    warning: Some(format!(
                        "warning: cannot read image {}: {error}",
                        path.display()
                    )),
                },
            };
            let _ = sender.send(message);
        });
    }

    /// Whether a picture of a few cells is clear. Half blocks are too coarse.
    fn draws_small(&self) -> bool {
        self.painter.graphics() && !self.painter.half_blocks()
    }

    /// What the view draws for `key`.
    fn art(&mut self, key: Option<&str>) -> Art<'_> {
        match key.and_then(|key| self.entries.get_mut(key)) {
            Some(Entry::Ready(Some(picture))) => Art::Ready(picture),
            Some(Entry::Loading) => Art::Loading,
            _ => Art::Missing,
        }
    }

    /// Whether some requested picture is still decoding.
    fn pending(&self) -> bool {
        self.entries
            .values()
            .any(|entry| matches!(entry, Entry::Loading))
    }

    /// Take every picture that finished decoding.
    fn poll(&mut self) -> Loaded {
        let mut loaded = Loaded::default();
        while let Ok(decoded) = self.receiver.try_recv() {
            loaded.changed = true;
            if let Some(warning) = decoded.warning {
                loaded.warnings.push(warning);
            }
            self.entries
                .insert(decoded.key, Entry::Ready(decoded.picture.map(Box::new)));
        }
        loaded
    }
}

/// What one poll of the worker threads turned up.
#[derive(Default)]
struct Loaded {
    /// A picture landed, or a file failed, so the frame must be redrawn.
    changed: bool,
    /// The warning of every file that did not read.
    warnings: Vec<String>,
}

/// The cover picture, when the bundle ships one and the file reads, with a
/// warning on stderr when it does not. Runs before the player opens.
fn load_cover(bundle: &Bundle) -> Option<DynamicImage> {
    let path = bundle.cover()?;
    match image::open(&path) {
        Ok(picture) => Some(picture),
        Err(error) => {
            eprintln!("warning: cannot read {}: {error}", path.display());
            None
        }
    }
}

/// A scene, item, or portrait picture, when its file reads, plus a warning
/// for the status bar when it does not. Only the tests decode through it;
/// the player loads its pictures on worker threads.
#[cfg(test)]
fn load_image(dir: &Path, painter: &Painter, path: &str) -> (Option<Picture>, Option<String>) {
    let path = dir.join(path);
    match image::open(&path) {
        Ok(picture) => (Some(painter.view(picture)), None),
        Err(error) => (
            None,
            Some(format!(
                "warning: cannot read image {}: {error}",
                path.display()
            )),
        ),
    }
}

fn action(event: TermEvent) -> Option<Action> {
    match event {
        TermEvent::Key(key) if key.kind == KeyEventKind::Press => key_action(key),
        TermEvent::Mouse(mouse) => mouse_action(mouse),
        _ => None,
    }
}

fn key_action(key: KeyEvent) -> Option<Action> {
    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => Some(Action::Quit),
        KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => Some(Action::Quit),
        KeyCode::Enter | KeyCode::Char(' ') => Some(Action::Confirm),
        KeyCode::Up | KeyCode::Char('k') => Some(Action::Up),
        KeyCode::Down | KeyCode::Char('j') => Some(Action::Down),
        KeyCode::Left => Some(Action::Left),
        KeyCode::Right => Some(Action::Right),
        KeyCode::PageUp => Some(Action::PageUp),
        KeyCode::PageDown => Some(Action::PageDown),
        KeyCode::Home => Some(Action::ScrollTop),
        KeyCode::End => Some(Action::ScrollBottom),
        KeyCode::Backspace => Some(Action::Close),
        KeyCode::Tab => Some(Action::NextPage),
        KeyCode::Char('s') => Some(Action::Open(View::Sheet)),
        KeyCode::Char('a') => Some(Action::Open(View::Map)),
        KeyCode::Char('i') => Some(Action::Open(View::Inventory)),
        KeyCode::Char('l') => Some(Action::Open(View::Log)),
        KeyCode::Char('m') => Some(Action::Open(View::Menu)),
        KeyCode::Char(digit) => digit
            .to_digit(10)
            .filter(|number| *number > 0)
            .map(|number| Action::Pick(number as usize - 1)),
        _ => None,
    }
}

fn mouse_action(mouse: MouseEvent) -> Option<Action> {
    let position = Position::new(mouse.column, mouse.row);
    match mouse.kind {
        MouseEventKind::Down(MouseButton::Left) => Some(Action::Click(position)),
        MouseEventKind::Moved => Some(Action::Hover(position)),
        MouseEventKind::ScrollUp => Some(Action::ScrollUp(WHEEL_ROWS)),
        MouseEventKind::ScrollDown => Some(Action::ScrollDown(WHEEL_ROWS)),
        _ => None,
    }
}

/// Mouse capture, released on drop. `ratatui::restore` does not release it.
struct MouseCapture;

impl MouseCapture {
    fn enable() -> io::Result<Self> {
        execute!(io::stdout(), EnableMouseCapture)?;
        Ok(Self)
    }
}

impl Drop for MouseCapture {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), DisableMouseCapture);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;

    fn press(code: KeyCode) -> TermEvent {
        TermEvent::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn moved(column: u16, row: u16) -> TermEvent {
        TermEvent::Mouse(MouseEvent {
            kind: MouseEventKind::Moved,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })
    }

    /// A directory of its own for one test, removed by `temp_dir`'s caller.
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "oink-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(dir.join("art")).unwrap();
        dir
    }

    #[test]
    fn a_hover_that_moves_no_highlight_needs_no_frame() {
        let mut app = crate::tui::app::tests::app();
        assert!(
            !apply(&mut app, moved(1, 1)).unwrap(),
            "a hover over nothing changes no state"
        );
        app.choice_areas = vec![Rect::new(0, 10, 20, 1), Rect::new(0, 11, 20, 1)];
        assert!(
            apply(&mut app, moved(5, 11)).unwrap(),
            "a hover over a choice moves the highlight"
        );
        assert_eq!(app.selected, 1);
        assert!(
            !apply(&mut app, moved(5, 11)).unwrap(),
            "the highlight is already there"
        );
        assert!(
            apply(&mut app, TermEvent::Resize(80, 24)).unwrap(),
            "a resize always repaints"
        );
    }

    #[test]
    fn a_hover_that_moves_the_pick_highlight_repaints() {
        let mut app = crate::tui::app::tests::pick_app();
        let list = app.combat_pick.as_ref().expect("the list is open");
        let rows = [
            (list.entries[0].id.clone(), Rect::new(0, 10, 20, 1)),
            (list.entries[1].id.clone(), Rect::new(0, 11, 20, 1)),
        ];
        app.pick_areas = rows.to_vec();
        assert!(
            apply(&mut app, moved(5, 11)).unwrap(),
            "a hover over the second row must repaint, or the highlight stays behind"
        );
        assert_eq!(app.pick_selection, 1);
        assert!(
            !apply(&mut app, moved(5, 11)).unwrap(),
            "the highlight is already there"
        );
    }

    #[test]
    fn a_hover_over_a_record_in_debug_repaints_the_frame() {
        let mut app = crate::tui::app::tests::app_debug();
        app.record_areas = vec![(0, Rect::new(0, 5, 20, 1))];
        assert!(
            apply(&mut app, moved(5, 5)).unwrap(),
            "entering a record must repaint, or the tooltip never shows"
        );
        assert_eq!(app.hovered, Some(0));
        assert!(
            !apply(&mut app, moved(5, 5)).unwrap(),
            "the hover is already there"
        );
        assert!(
            apply(&mut app, moved(1, 1)).unwrap(),
            "leaving a record must repaint, or the tooltip never leaves"
        );
        assert_eq!(app.hovered, None);

        // Without debug a hover over the same record repaints nothing.
        let mut quiet = crate::tui::app::tests::app();
        quiet.record_areas = vec![(0, Rect::new(0, 5, 20, 1))];
        assert!(
            !apply(&mut quiet, moved(5, 5)).unwrap(),
            "no tooltip without debug, no repaint either"
        );
    }

    #[test]
    fn a_picture_loads_on_a_worker_thread() {
        let dir = temp_dir("loader");
        std::fs::write(
            dir.join("art/test.pgm"),
            "P2\n# a tiny gradient\n3 2\n255\n0 127 255\n255 127 0\n",
        )
        .unwrap();
        let mut loader = Loader::new(&dir, Painter::halfblocks());
        assert!(matches!(loader.art(Some("art/test.pgm")), Art::Missing));
        loader.want("art/test.pgm");
        assert!(loader.pending());
        assert!(matches!(loader.art(Some("art/test.pgm")), Art::Loading));
        let mut ready = false;
        for _ in 0..200 {
            loader.poll();
            if matches!(loader.art(Some("art/test.pgm")), Art::Ready(_)) {
                ready = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(ready, "the worker thread decodes the picture");
        assert!(!loader.pending());
        assert!(
            matches!(loader.art(Some("art/test.pgm")), Art::Ready(_)),
            "a decoded picture stays cached"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_broken_picture_warns_once_and_shows_nothing() {
        let dir = temp_dir("broken");
        let mut loader = Loader::new(&dir, Painter::halfblocks());
        loader.want("art/missing.png");
        let mut warnings = Vec::new();
        for _ in 0..200 {
            warnings.extend(loader.poll().warnings);
            if !loader.pending() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("art/missing.png"), "{warnings:?}");
        assert!(matches!(loader.art(Some("art/missing.png")), Art::Missing));
        // A picture asked for twice starts one worker only.
        loader.want("art/missing.png");
        assert!(!loader.pending());
        assert!(loader.poll().warnings.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_text_painter_requests_no_picture() {
        let dir = temp_dir("text");
        let mut loader = Loader::new(&dir, Painter::probe(Images::Text));
        loader.want("art/test.pgm");
        assert!(!loader.pending(), "text mode never decodes a picture");
        assert!(matches!(loader.art(Some("art/test.pgm")), Art::Missing));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn keys_map_to_actions() {
        assert_eq!(action(press(KeyCode::Char('1'))), Some(Action::Pick(0)));
        assert_eq!(action(press(KeyCode::Char('9'))), Some(Action::Pick(8)));
        assert_eq!(action(press(KeyCode::Char('0'))), None);
        assert_eq!(action(press(KeyCode::Char('x'))), None);
        assert_eq!(action(press(KeyCode::Enter)), Some(Action::Confirm));
        assert_eq!(action(press(KeyCode::Char('j'))), Some(Action::Down));
        assert_eq!(action(press(KeyCode::Up)), Some(Action::Up));
        assert_eq!(action(press(KeyCode::Backspace)), Some(Action::Close));
        assert_eq!(
            action(press(KeyCode::Char('s'))),
            Some(Action::Open(View::Sheet))
        );
        assert_eq!(
            action(press(KeyCode::Char('a'))),
            Some(Action::Open(View::Map))
        );
        assert_eq!(
            action(press(KeyCode::Char('i'))),
            Some(Action::Open(View::Inventory))
        );
        assert_eq!(
            action(press(KeyCode::Char('l'))),
            Some(Action::Open(View::Log))
        );
        assert_eq!(
            action(press(KeyCode::Char('m'))),
            Some(Action::Open(View::Menu))
        );
        assert_eq!(action(press(KeyCode::Esc)), Some(Action::Quit));
        assert_eq!(
            action(TermEvent::Key(KeyEvent::new(
                KeyCode::Char('c'),
                KeyModifiers::CONTROL
            ))),
            Some(Action::Quit)
        );
        let mut release = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
        release.kind = KeyEventKind::Release;
        assert_eq!(action(TermEvent::Key(release)), None);
    }

    #[test]
    fn mouse_events_map_to_actions() {
        let click = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 4,
            row: 7,
            modifiers: KeyModifiers::NONE,
        };
        assert_eq!(
            action(TermEvent::Mouse(click)),
            Some(Action::Click(Position::new(4, 7)))
        );
        let wheel = MouseEvent {
            kind: MouseEventKind::ScrollDown,
            ..click
        };
        assert_eq!(
            action(TermEvent::Mouse(wheel)),
            Some(Action::ScrollDown(WHEEL_ROWS))
        );
        assert_eq!(action(TermEvent::Resize(80, 24)), None);
    }

    #[test]
    fn a_pnm_scene_image_loads_and_draws() {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        let dir = std::env::temp_dir().join(format!(
            "oink-image-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(dir.join("art")).unwrap();
        std::fs::write(
            dir.join("art/test.pgm"),
            "P2\n# a tiny gradient\n3 2\n255\n0 127 255\n255 127 0\n",
        )
        .unwrap();

        let painter = Painter::halfblocks();
        let (picture, warning) = load_image(&dir, &painter, "art/test.pgm");
        assert!(warning.is_none(), "{warning:?}");
        let mut picture = picture.expect("the ASCII PGM loads");
        let mut terminal = Terminal::new(TestBackend::new(8, 4)).unwrap();
        terminal
            .draw(|frame| picture.render(frame, frame.area()))
            .unwrap();

        // Half blocks paint the picture even when the terminal has no
        // graphics protocol; the player asks for them with --images
        // halfblocks.
        let drawn: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(
            drawn.contains('▀') || drawn.contains('▄'),
            "the picture draws half blocks: {drawn:?}"
        );

        let _ = std::fs::remove_dir_all(dir);
    }
}

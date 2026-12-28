use std::io::Write;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::{fs, io, iter};

use oink_bundle::archive::MAX_ARCHIVE;
use oink_bundle::Archive;
use oink_core::data::GameData;
use serde::Serialize;

use crate::story::{title_of, Page, Save, Story};

pub const NUMBERED_SLOTS: usize = 3;
const DEMO: &str = "demo";
const EXTENSION: &str = "oink";
const LONGEST_FILE_STEM: usize = 60;
const WINDOWS_DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "com", "lpt"];

pub struct Library {
    folder: PathBuf,
    saves: PathBuf,
    demo: &'static str,
    open: Option<Open>,
}

struct Open {
    story: Story,
    id: String,
    saves: PathBuf,
    warning: Option<String>,
}

impl Open {
    fn autosave(&mut self) {
        self.warning = write_save(&Slot::Auto.path(&self.saves), &self.story)
            .err()
            .map(|error| format!("The autosave failed. {error}"));
    }
}

#[derive(Debug, Serialize)]
pub struct Shelf {
    pub folder: String,
    pub games: Vec<Game>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Game {
    pub id: String,
    pub title: String,
    pub started: bool,
    pub error: Option<String>,
}

impl Library {
    pub fn new(folder: PathBuf, saves: PathBuf, demo: &'static str) -> Self {
        Self {
            folder,
            saves,
            demo,
            open: None,
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn set_folder(&mut self, folder: PathBuf) {
        self.folder = folder;
    }

    pub fn shelf(&self) -> Shelf {
        let mut games = vec![self.game(DEMO.to_owned())];
        let (mut files, error) = match self.files() {
            Ok(files) => (files, None),
            Err(error) => (Vec::new(), Some(error)),
        };
        files.sort();
        games.extend(files.into_iter().map(|id| self.game(id)));
        Shelf {
            folder: self.folder.display().to_string(),
            games,
            error,
        }
    }

    fn files(&self) -> Result<Vec<String>, String> {
        let failed = |error: io::Error| {
            format!(
                "The folder {} does not open: {error}",
                self.folder.display()
            )
        };
        fs::create_dir_all(&self.folder).map_err(failed)?;
        Ok(fs::read_dir(&self.folder)
            .map_err(failed)?
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case(EXTENSION))
            })
            .filter_map(|path| Some(path.file_name()?.to_str()?.to_owned()))
            .collect())
    }

    fn game(&self, id: String) -> Game {
        match self.archive(&id) {
            Ok(archive) => Game {
                started: Slot::Auto.path(&self.saves_of(&archive)).exists(),
                title: archive_title(&archive),
                error: None,
                id,
            },
            Err(error) => Game {
                title: id.clone(),
                id,
                started: false,
                error: Some(error),
            },
        }
    }

    fn archive(&self, id: &str) -> Result<Archive, String> {
        if id == DEMO {
            return decode(self.demo);
        }
        let name = Path::new(id)
            .file_name()
            .ok_or_else(|| format!("{id} is not a game file."))?;
        let path = self.folder.join(name);
        refuse_huge(&path)?;
        let text =
            fs::read_to_string(path).map_err(|error| format!("{id} does not open: {error}"))?;
        decode(&text)
    }

    fn saves_of(&self, archive: &Archive) -> PathBuf {
        self.saves.join(format!("{:016x}", archive.fingerprint()))
    }

    pub fn import(&self, bytes: Vec<u8>) -> Result<String, String> {
        let text = String::from_utf8(bytes).map_err(|_| "This is not an oink game.".to_owned())?;
        let archive = decode(&text)?;
        let same = |id: &String| {
            self.archive(id).is_ok_and(|other| {
                other.fingerprint() == archive.fingerprint()
                    && other.config == archive.config
                    && other.images == archive.images
            })
        };
        let mut known = iter::once(DEMO.to_owned()).chain(self.files()?);
        if let Some(id) = known.find(same) {
            return Ok(id);
        }
        let stem = slug(&archive_title(&archive));
        let id = (1..)
            .map(|number| match number {
                1 => format!("{stem}.{EXTENSION}"),
                _ => format!("{stem}-{number}.{EXTENSION}"),
            })
            .find(|id| !self.folder.join(id).exists())
            .expect("some number is free");
        write_atomically(&self.folder.join(&id), &text)?;
        Ok(id)
    }

    pub fn open(&mut self, id: &str, seed: Option<u64>) -> Result<&Story, String> {
        let archive = self.archive(id)?;
        let saves = self.saves_of(&archive);
        let mut story = guarded(|| Story::open(archive, seed))?;
        let auto = Slot::Auto.path(&saves);
        let mut warning = None;
        if auto.exists() {
            if let Err(error) = read_save(&auto).and_then(|save| guarded(|| story.restore(&save))) {
                story = Story::open(self.archive(id)?, seed)?;
                let _ = fs::rename(&auto, auto.with_extension("old.json"));
                warning = Some(format!("The game starts from the beginning. {error}"));
            }
        }
        let open = Open {
            story,
            id: id.to_owned(),
            saves,
            warning,
        };
        Ok(&self.open.insert(open).story)
    }

    pub fn restart(&mut self, seed: Option<u64>) -> Result<&Story, String> {
        let open = self.open.as_ref().ok_or_else(no_game)?;
        let id = open.id.clone();
        let archive = self.archive(&id)?;
        let saves = self.saves_of(&archive);
        let mut open = Open {
            story: guarded(|| Story::open(archive, seed))?,
            id,
            saves,
            warning: None,
        };
        open.autosave();
        Ok(&self.open.insert(open).story)
    }

    pub fn play_and_autosave(
        &mut self,
        step: impl FnOnce(&mut Story) -> Result<(), String>,
    ) -> Result<&Story, String> {
        let open = self.open.as_mut().ok_or_else(no_game)?;
        let before = open.story.save()?;
        let done = guarded(|| step(&mut open.story));
        if let Err(error) = done {
            if self.rewind(&before).is_err() {
                self.close();
            }
            return Err(error);
        }
        self.open.as_mut().ok_or_else(no_game)?.autosave();
        self.story()
    }

    fn rewind(&mut self, before: &Save) -> Result<(), String> {
        let open = self.open.as_ref().ok_or_else(no_game)?;
        let archive = self.archive(&open.id)?;
        let open = self.open.as_mut().ok_or_else(no_game)?;
        open.story.rewind(archive, before)
    }

    pub fn story(&self) -> Result<&Story, String> {
        self.open
            .as_ref()
            .map(|open| &open.story)
            .ok_or_else(no_game)
    }

    pub fn page(&self) -> Result<Page, String> {
        let open = self.open.as_ref().ok_or_else(no_game)?;
        Ok(Page {
            warning: open.warning.clone(),
            ..open.story.page()
        })
    }

    pub fn close(&mut self) {
        self.open = None;
    }

    pub fn save(&self, slot: usize) -> Result<(), String> {
        let open = self.open.as_ref().ok_or_else(no_game)?;
        write_save(&Slot::numbered(slot)?.path(&open.saves), &open.story)
    }

    pub fn load(&mut self, slot: usize) -> Result<&Story, String> {
        let open = self.open.as_ref().ok_or_else(no_game)?;
        let save = read_save(&Slot::numbered(slot)?.path(&open.saves))?;
        self.play_and_autosave(|story| story.restore(&save))
    }

    pub fn slots(&self) -> Result<Vec<Option<String>>, String> {
        let open = self.open.as_ref().ok_or_else(no_game)?;
        Ok((1..=NUMBERED_SLOTS)
            .map(|slot| {
                read_save(&Slot::Numbered(slot).path(&open.saves))
                    .ok()
                    .map(|save| save.label)
            })
            .collect())
    }
}

fn guarded<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    panic::catch_unwind(AssertUnwindSafe(work))
        .unwrap_or_else(|_| Err("The story has an error, so it cannot go on.".to_owned()))
}

fn no_game() -> String {
    "No game is open.".to_owned()
}

fn decode(text: &str) -> Result<Archive, String> {
    Archive::decode(text).map_err(|error| format!("This is not a valid oink game: {error}"))
}

pub fn refuse_huge(path: &Path) -> Result<(), String> {
    match fs::metadata(path) {
        Ok(file) if file.len() > MAX_ARCHIVE as u64 => {
            Err(format!("{} is too large for a game.", path.display()))
        }
        _ => Ok(()),
    }
}

fn archive_title(archive: &Archive) -> String {
    let configured = GameData::from_yaml(&archive.config, &archive.rulebook)
        .map(|data| data.config.title)
        .unwrap_or_default();
    title_of(archive, &configured)
}

fn slug(title: &str) -> String {
    let words: Vec<String> = title
        .split(|letter: char| !letter.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    let stem: String = words.join("-").chars().take(LONGEST_FILE_STEM).collect();
    let device = stem.trim_end_matches(|letter: char| letter.is_ascii_digit());
    if stem.is_empty() {
        "game".to_owned()
    } else if WINDOWS_DEVICES.contains(&device) {
        format!("game-{stem}")
    } else {
        stem
    }
}

enum Slot {
    Auto,
    Numbered(usize),
}

impl Slot {
    fn numbered(number: usize) -> Result<Self, String> {
        if (1..=NUMBERED_SLOTS).contains(&number) {
            Ok(Self::Numbered(number))
        } else {
            Err(format!("There is no save slot {number}."))
        }
    }

    fn path(&self, saves: &Path) -> PathBuf {
        saves.join(match self {
            Self::Auto => "auto.json".to_owned(),
            Self::Numbered(number) => format!("slot-{number}.json"),
        })
    }
}

fn read_save(path: &Path) -> Result<Save, String> {
    let text =
        fs::read_to_string(path).map_err(|error| format!("The save does not open: {error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("The save does not load: {error}"))
}

fn write_save(path: &Path, story: &Story) -> Result<(), String> {
    let text = serde_json::to_string(&story.save()?)
        .map_err(|error| format!("The game does not save: {error}"))?;
    write_atomically(path, &text)
}

fn write_atomically(path: &Path, text: &str) -> Result<(), String> {
    let temporary = path.with_extension("tmp");
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::File::create(&temporary))
        .and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, path))
        .map_err(|error| format!("{} does not write: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> &'static str {
        let folder = Path::new("../../oink-core/tests/fixtures");
        Box::leak(
            Archive::pack(folder)
                .unwrap()
                .encode()
                .unwrap()
                .into_boxed_str(),
        )
    }

    fn library(name: &str) -> Library {
        let root = std::env::temp_dir().join(format!("oink-tauri-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        Library::new(root.join("games"), root.join("saves"), fixture())
    }

    fn seen(story: &Story) -> String {
        let page = story.page();
        serde_json::to_string(&(page.paragraphs, page.choices)).unwrap()
    }

    #[test]
    fn a_game_reopens_where_the_reader_left_it() {
        let mut library = library("reopen");
        let first = seen(library.open(DEMO, Some(7)).unwrap());
        let second = seen(library.play_and_autosave(|story| story.choose(0)).unwrap());
        assert_ne!(first, second);
        assert_eq!(seen(library.open(DEMO, Some(7)).unwrap()), second);
        assert_eq!(seen(library.restart(Some(7)).unwrap()), first);
    }

    #[test]
    fn a_slot_brings_back_its_scene() {
        let mut library = library("slots");
        let story = library.open(DEMO, Some(7)).unwrap();
        let (first, label) = (seen(story), story.save().unwrap().label);
        library.save(2).unwrap();
        library.play_and_autosave(|story| story.choose(0)).unwrap();
        assert_eq!(seen(library.load(2).unwrap()), first);
        assert_eq!(library.slots().unwrap(), [None, Some(label), None]);
        assert!(library.save(0).is_err());
        assert!(library.load(4).is_err());
    }

    #[test]
    fn an_import_copies_once_and_refuses_other_files() {
        let library = library("import");
        assert_eq!(library.import(fixture().into()).unwrap(), DEMO);
        let other = repacked(|archive| archive.config.push_str("\n# other\n"));
        let id = library.import(other.clone()).unwrap();
        assert_eq!(library.import(other).unwrap(), id);
        assert_eq!(library.shelf().games.len(), 2);
        assert!(library.import(b"hello".to_vec()).is_err());
        fs::write(library.folder().join("bad.oink"), "{}").unwrap();
        let shelf = library.shelf();
        assert_eq!(shelf.games.iter().filter(|g| g.error.is_some()).count(), 1);
    }

    #[test]
    fn an_id_cannot_leave_the_library_folder() {
        let library = library("escape");
        library.shelf();
        fs::write(library.folder().join("../secret.oink"), fixture()).unwrap();
        assert!(library.archive("../secret.oink").is_err());
    }

    fn repacked(change: impl FnOnce(&mut Archive)) -> Vec<u8> {
        let mut archive = decode(fixture()).unwrap();
        change(&mut archive);
        archive.encode().unwrap().into_bytes()
    }

    #[test]
    fn a_damaged_autosave_does_not_lock_the_game() {
        let mut library = library("damaged");
        let first = seen(library.open(DEMO, Some(7)).unwrap());
        library.play_and_autosave(|story| story.choose(0)).unwrap();
        let auto = Slot::Auto.path(&library.open.as_ref().unwrap().saves);
        fs::write(&auto, "{").unwrap();
        assert_eq!(seen(library.open(DEMO, Some(7)).unwrap()), first);
        assert!(library.page().unwrap().warning.is_some());
        assert!(!auto.exists());
        assert!(auto.with_extension("old.json").exists());
    }

    #[test]
    fn a_failed_autosave_still_shows_the_new_scene() {
        let mut library = library("full");
        let first = seen(library.open(DEMO, Some(7)).unwrap());
        fs::create_dir_all(library.saves.parent().unwrap()).unwrap();
        fs::write(&library.saves, "not a folder").unwrap();
        let second = seen(library.play_and_autosave(|story| story.choose(0)).unwrap());
        assert_ne!(first, second);
        assert!(library.page().unwrap().warning.is_some());
    }

    #[test]
    fn a_missing_folder_keeps_the_demo_on_the_shelf() {
        let library = library("missing");
        fs::create_dir_all(library.folder().parent().unwrap()).unwrap();
        fs::write(library.folder(), "not a folder").unwrap();
        let shelf = library.shelf();
        assert_eq!(shelf.games.len(), 1);
        assert!(shelf.error.is_some());
    }

    #[test]
    fn an_import_keeps_a_game_with_new_pictures() {
        let library = library("pictures");
        let old = repacked(|archive| {
            archive.images.insert("a.png".to_owned(), vec![1]);
        });
        let new = repacked(|archive| {
            archive.images.insert("a.png".to_owned(), vec![2]);
        });
        let id = library.import(old.clone()).unwrap();
        assert_ne!(library.import(new).unwrap(), id);
        assert_eq!(library.import(old).unwrap(), id);
    }

    #[test]
    fn begin_again_follows_a_replaced_game_file() {
        let mut library = library("replaced");
        let new = |text: &'static str| repacked(|archive| archive.rulebook.push_str(text));
        let id = library.import(new("\n# one\n")).unwrap();
        library.open(&id, Some(7)).unwrap();
        fs::write(library.folder().join(&id), new("\n# two\n")).unwrap();
        library.restart(Some(7)).unwrap();
        library.play_and_autosave(|story| story.choose(0)).unwrap();
        let left = seen(library.story().unwrap());
        assert_eq!(seen(library.open(&id, Some(7)).unwrap()), left);
    }

    #[test]
    fn a_file_name_is_short_and_not_a_windows_device() {
        assert_eq!(slug(&"a".repeat(300)).len(), LONGEST_FILE_STEM);
        assert_eq!(slug("Con"), "game-con");
        assert_eq!(slug("COM1"), "game-com1");
        assert_eq!(slug("!"), "game");
        assert_eq!(slug("The High Pass"), "the-high-pass");
    }

    fn broken(ink: &str) -> Library {
        let folder = std::env::temp_dir().join(format!(
            "oink-tauri-ink-{}-{}",
            ink.len(),
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let fixtures = Path::new("../../oink-core/tests/fixtures");
        for name in ["config.yaml", "rulebook.yaml"] {
            fs::copy(fixtures.join(name), folder.join(name)).unwrap();
        }
        fs::write(folder.join("story.ink"), ink).unwrap();
        let demo = Archive::pack(&folder).unwrap().encode().unwrap();
        Library::new(
            folder.join("games"),
            folder.join("saves"),
            Box::leak(demo.into_boxed_str()),
        )
    }

    #[test]
    fn a_failed_turn_leaves_the_game_as_it_was() {
        let ink = "VAR zero = 0\nStart.\n+ [Break]\n  Count {1 / zero}.\n  -> END\n+ [Go on]\n  Fine.\n  -> END\n";
        let mut library = broken(ink);
        let first = seen(library.open(DEMO, Some(7)).unwrap());
        assert!(library.play_and_autosave(|story| story.choose(0)).is_err());
        assert_eq!(seen(library.story().unwrap()), first);
        library.save(1).unwrap();
        library.load(1).unwrap();
        let next = seen(library.play_and_autosave(|story| story.choose(1)).unwrap());
        assert!(next.contains("Fine."), "{next}");
    }

    #[test]
    fn a_story_that_cannot_open_keeps_the_open_game() {
        let mut library = broken("VAR zero = 0\nCount {1 / zero}.\n-> END\n");
        fs::create_dir_all(library.folder()).unwrap();
        fs::write(library.folder().join("good.oink"), fixture()).unwrap();
        let first = seen(library.open("good.oink", Some(7)).unwrap());
        assert!(library.open(DEMO, Some(7)).is_err());
        assert_eq!(seen(library.story().unwrap()), first);
    }
}

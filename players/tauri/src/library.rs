use std::path::{Path, PathBuf};
use std::{fs, io};

use oink_bundle::Archive;
use oink_core::data::GameData;
use serde::Serialize;

use crate::story::{title_of, Save, Story};

pub const NUMBERED_SLOTS: usize = 3;
const DEMO: &str = "demo";
const EXTENSION: &str = "oink";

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
}

#[derive(Debug, Serialize)]
pub struct Shelf {
    pub folder: String,
    pub games: Vec<Game>,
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

    pub fn shelf(&self) -> Result<Shelf, String> {
        let mut games = vec![self.game(DEMO.to_owned())];
        let mut files = self.files()?;
        files.sort();
        games.extend(files.into_iter().map(|id| self.game(id)));
        Ok(Shelf {
            folder: self.folder.display().to_string(),
            games,
        })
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
        let text = fs::read_to_string(self.folder.join(name))
            .map_err(|error| format!("{id} does not open: {error}"))?;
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
                other.fingerprint() == archive.fingerprint() && other.config == archive.config
            })
        };
        if let Some(id) = self.files()?.into_iter().find(same) {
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
        let mut story = Story::open(archive, seed)?;
        let auto = Slot::Auto.path(&saves);
        if auto.exists() {
            story.restore(&read_save(&auto)?)?;
        }
        let open = Open {
            story,
            id: id.to_owned(),
            saves,
        };
        Ok(&self.open.insert(open).story)
    }

    pub fn restart(&mut self, seed: Option<u64>) -> Result<&Story, String> {
        let open = self.open.as_ref().ok_or_else(no_game)?;
        let id = open.id.clone();
        let story = Story::open(self.archive(&id)?, seed)?;
        let open = self.open.as_mut().ok_or_else(no_game)?;
        open.story = story;
        write_save(&Slot::Auto.path(&open.saves), &open.story)?;
        Ok(&open.story)
    }

    pub fn play_and_autosave(
        &mut self,
        step: impl FnOnce(&mut Story) -> Result<(), String>,
    ) -> Result<&Story, String> {
        let open = self.open.as_mut().ok_or_else(no_game)?;
        step(&mut open.story)?;
        write_save(&Slot::Auto.path(&open.saves), &open.story)?;
        Ok(&open.story)
    }

    pub fn story(&self) -> Result<&Story, String> {
        self.open
            .as_ref()
            .map(|open| &open.story)
            .ok_or_else(no_game)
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

fn no_game() -> String {
    "No game is open.".to_owned()
}

fn decode(text: &str) -> Result<Archive, String> {
    Archive::decode(text).map_err(|error| format!("This is not a valid oink game: {error}"))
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
    if words.is_empty() {
        "game".to_owned()
    } else {
        words.join("-")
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
        .and_then(|()| fs::write(&temporary, text))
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
        let id = library.import(fixture().into()).unwrap();
        assert_eq!(library.import(fixture().into()).unwrap(), id);
        assert_eq!(library.shelf().unwrap().games.len(), 2);
        assert!(library.import(b"hello".to_vec()).is_err());
        fs::write(library.folder().join("bad.oink"), "{}").unwrap();
        let shelf = library.shelf().unwrap();
        assert_eq!(shelf.games.iter().filter(|g| g.error.is_some()).count(), 1);
    }

    #[test]
    fn an_id_cannot_leave_the_library_folder() {
        let library = library("escape");
        library.shelf().unwrap();
        fs::write(library.folder().join("../secret.oink"), fixture()).unwrap();
        assert!(library.archive("../secret.oink").is_err());
    }
}

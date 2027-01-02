//! A game bundle: one directory with `config.yaml`, `rulebook.yaml`, and
//! `story.ink` (or a precompiled `story.ink.json`). A `cover.png` is optional.
//!
//! The types and file names build without the `fs` feature. Reading a
//! directory ([`Bundle::open`], [`Bundle::cover`]) needs `fs`.

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::PathBuf;

pub const CONFIG: &str = "config.yaml";
pub const RULEBOOK: &str = "rulebook.yaml";
pub const STORY_INK: &str = "story.ink";
pub const STORY_JSON: &str = "story.ink.json";
pub const COVER: &str = "cover.png";

/// The story source, as found in the bundle.
#[derive(Debug)]
pub enum Story {
    /// Ink source, compiled when the engine loads it.
    Ink(String),
    /// Precompiled ink JSON, loaded as is.
    Json(String),
}

#[derive(Debug)]
pub struct Bundle {
    pub dir: PathBuf,
    pub config: String,
    pub rulebook: String,
    pub story: Story,
    /// The source of each extension script, by its path in the bundle.
    pub scripts: BTreeMap<String, String>,
}

#[derive(Debug)]
pub enum BundleError {
    NotADirectory(PathBuf),
    Read {
        path: PathBuf,
        source: io::Error,
    },
    MissingStory(PathBuf),
    /// A script path is absolute or escapes the bundle directory.
    UnsafePath(String),
    /// The configuration does not parse.
    Config(String),
}

impl fmt::Display for BundleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BundleError::NotADirectory(path) => {
                write!(f, "{} is not a directory", path.display())
            }
            BundleError::Read { path, source } => {
                write!(f, "cannot read {}: {source}", path.display())
            }
            BundleError::Config(problem) => write!(f, "config.yaml: {problem}"),
            BundleError::UnsafePath(path) => {
                write!(f, "script path {path} must stay inside the bundle")
            }
            BundleError::MissingStory(dir) => write!(
                f,
                "{} has no {STORY_INK} and no {STORY_JSON}",
                dir.display()
            ),
        }
    }
}

impl std::error::Error for BundleError {}

#[cfg(feature = "fs")]
impl Bundle {
    /// Read the three bundle files from `dir`. The Ink source wins when
    /// both the source and the precompiled JSON exist.
    pub fn open(dir: &std::path::Path) -> Result<Self, BundleError> {
        use std::fs;
        use std::path::Path;

        fn read(dir: &Path, name: &str) -> Result<String, BundleError> {
            let path = dir.join(name);
            fs::read_to_string(&path).map_err(|source| BundleError::Read { path, source })
        }

        if !dir.is_dir() {
            return Err(BundleError::NotADirectory(dir.to_path_buf()));
        }
        let config = read(dir, CONFIG)?;
        let rulebook = read(dir, RULEBOOK)?;
        let story = if dir.join(STORY_INK).is_file() {
            Story::Ink(read(dir, STORY_INK)?)
        } else if dir.join(STORY_JSON).is_file() {
            Story::Json(read(dir, STORY_JSON)?)
        } else {
            return Err(BundleError::MissingStory(dir.to_path_buf()));
        };
        let mut scripts = BTreeMap::new();
        for extension in extensions(&config)? {
            if !stays_inside(&extension.script) {
                return Err(BundleError::UnsafePath(extension.script));
            }
            let source = read(dir, &extension.script)?;
            scripts.insert(extension.script, source);
        }
        Ok(Self {
            dir: dir.to_path_buf(),
            config,
            rulebook,
            story,
            scripts,
        })
    }

    /// The cover picture, when the bundle ships one.
    pub fn cover(&self) -> Option<PathBuf> {
        let path = self.dir.join(COVER);
        path.is_file().then_some(path)
    }
}

/// The extensions that the config declares.
#[cfg(feature = "fs")]
pub(crate) fn extensions(
    config: &str,
) -> Result<Vec<oink_core::extension::ExtensionConfig>, BundleError> {
    oink_core::data::Config::from_yaml(config)
        .map(|config| config.extensions)
        .map_err(|error| BundleError::Config(error.to_string()))
}

/// Whether a path from a game is relative and stays inside the bundle.
pub(crate) fn stays_inside(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && std::path::Path::new(path)
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)))
}

#[cfg(all(test, feature = "fs"))]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oink-bundle-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn opens_a_directory_with_ink_source() {
        let dir = temp_dir("ink");
        fs::write(dir.join(CONFIG), "title: T\n").unwrap();
        fs::write(dir.join(RULEBOOK), "resources: {}\n").unwrap();
        fs::write(dir.join(STORY_INK), "Hi.\n-> END\n").unwrap();
        fs::write(dir.join(STORY_JSON), "{}").unwrap();

        let bundle = Bundle::open(&dir).unwrap();
        assert_eq!(bundle.config, "title: T\n");
        assert!(matches!(bundle.story, Story::Ink(ref source) if source.starts_with("Hi.")));
        assert!(bundle.cover().is_none());

        fs::write(dir.join(COVER), b"not really a png").unwrap();
        assert_eq!(bundle.cover(), Some(dir.join(COVER)));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_script_stays_inside_the_bundle() {
        let dir = temp_dir("script");
        fs::write(dir.join(RULEBOOK), "resources: {}\n").unwrap();
        fs::write(dir.join(STORY_JSON), "{}").unwrap();
        for path in ["../bag.rhai", "/bag.rhai"] {
            let config = format!("title: T\nextensions: [{{ id: bag, script: {path} }}]\n");
            fs::write(dir.join(CONFIG), config).unwrap();
            let error = Bundle::open(&dir).unwrap_err();
            assert!(matches!(error, BundleError::UnsafePath(_)), "{error}");
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_wrong_extension_entry_does_not_become_a_game_without_it() {
        let dir = temp_dir("entry");
        fs::write(dir.join(RULEBOOK), "resources: {}\n").unwrap();
        fs::write(dir.join(STORY_JSON), "{}").unwrap();
        let config = "title: T\nextensions: [{ id: bag, script: bag.rhai, picture: [] }]\n";
        fs::write(dir.join(CONFIG), config).unwrap();
        let error = Bundle::open(&dir).unwrap_err().to_string();
        assert!(error.contains("picture"), "{error}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn falls_back_to_precompiled_json() {
        let dir = temp_dir("json");
        fs::write(dir.join(CONFIG), "title: T\n").unwrap();
        fs::write(dir.join(RULEBOOK), "resources: {}\n").unwrap();
        fs::write(dir.join(STORY_JSON), "{}").unwrap();

        let bundle = Bundle::open(Path::new(&dir)).unwrap();
        assert!(matches!(bundle.story, Story::Json(ref json) if json == "{}"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reports_what_is_missing() {
        let dir = temp_dir("missing");
        let error = Bundle::open(&dir.join("nope")).unwrap_err();
        assert!(error.to_string().ends_with("is not a directory"), "{error}");

        let error = Bundle::open(&dir).unwrap_err();
        assert!(error.to_string().contains(CONFIG), "{error}");

        fs::write(dir.join(CONFIG), "title: T\n").unwrap();
        fs::write(dir.join(RULEBOOK), "resources: {}\n").unwrap();
        let error = Bundle::open(&dir).unwrap_err();
        assert!(matches!(error, BundleError::MissingStory(_)), "{error}");
        fs::remove_dir_all(&dir).unwrap();
    }
}

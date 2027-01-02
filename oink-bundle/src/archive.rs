//! The `.oink` archive: one bundle as one versioned JSON envelope.
//!
//! The envelope carries the two YAML documents, the precompiled story
//! JSON, and the pictures as base64. A player with brokered file access
//! (the Kobo app) downloads one envelope and calls [`Archive::decode`]
//! and [`Archive::load`]; no filesystem and no Ink compiler are involved.
//! [`Archive::pack`] (feature `fs`) builds the envelope from a bundle
//! directory and compiles `story.ink` on the host.

use std::collections::BTreeMap;
use std::fmt;
#[cfg(feature = "fs")]
use std::path::Path;

use base64::Engine as _;
use serde_json::{Map, Value};

use crate::bundle::Story;
use crate::game;

/// The `format` field of every envelope.
pub const FORMAT: &str = "oink-bundle";
/// The envelope version of a game without extensions.
pub const VERSION: u64 = 1;
/// The envelope version of a game with extensions. An older player would
/// ignore the scripts and play by other rules, so it must refuse the file.
pub const EXTENSIONS_VERSION: u64 = 2;
/// Content limit in bytes, before base64. The Cobalt shelf download
/// limit is 32 MiB and base64 adds one third, so 24 MiB stays inside it
/// even after escaping. The serialized envelope is checked against
/// [`MAX_ARCHIVE`] as well, because escaping can push it over.
pub const MAX_CONTENT: usize = 24 * 1024 * 1024;
/// Serialized envelope limit in bytes: the Cobalt shelf download limit.
pub const MAX_ARCHIVE: usize = 32 * 1024 * 1024;

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

/// One packed bundle.
#[derive(Debug)]
pub struct Archive {
    pub title: String,
    pub config: String,
    pub rulebook: String,
    pub story_json: String,
    /// Pictures by bundle-relative path, for example `art/door.png`.
    pub images: BTreeMap<String, Vec<u8>>,
    /// Extension scripts by bundle-relative path.
    pub scripts: BTreeMap<String, String>,
}

#[derive(Debug)]
pub enum ArchiveError {
    /// The bundle directory could not be read (feature `fs`).
    Bundle(crate::bundle::BundleError),
    /// The Ink source did not compile (feature `fs`).
    Compile(String),
    /// A referenced picture could not be read (feature `fs`).
    Image {
        path: String,
        source: std::io::Error,
    },
    /// A picture path is absolute or escapes the bundle directory.
    UnsafePath(String),
    /// The content exceeds [`MAX_CONTENT`].
    TooLarge { bytes: usize, limit: usize },
    /// The serialized envelope exceeds [`MAX_ARCHIVE`].
    ArchiveTooLarge { bytes: usize, limit: usize },
    /// The envelope is not a valid `oink-bundle` of a known version.
    Invalid(String),
}

impl fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArchiveError::Bundle(error) => write!(f, "{error}"),
            ArchiveError::Compile(error) => write!(f, "cannot compile the story: {error}"),
            ArchiveError::Image { path, source } => {
                write!(f, "cannot read picture {path}: {source}")
            }
            ArchiveError::UnsafePath(path) => {
                write!(f, "picture path {path} must stay inside the bundle")
            }
            ArchiveError::TooLarge { bytes, limit } => write!(
                f,
                "the bundle content is {bytes} bytes, over the {limit} byte limit"
            ),
            ArchiveError::ArchiveTooLarge { bytes, limit } => write!(
                f,
                "the archive is {bytes} bytes, over the {limit} byte download limit"
            ),
            ArchiveError::Invalid(error) => write!(f, "invalid archive: {error}"),
        }
    }
}

impl std::error::Error for ArchiveError {}

impl From<crate::bundle::BundleError> for ArchiveError {
    fn from(error: crate::bundle::BundleError) -> Self {
        ArchiveError::Bundle(error)
    }
}

impl Archive {
    /// The content size in bytes, before base64.
    pub fn content_bytes(&self) -> usize {
        self.config.len()
            + self.rulebook.len()
            + self.story_json.len()
            + self.images.values().map(Vec::len).sum::<usize>()
            + self.scripts.values().map(String::len).sum::<usize>()
    }

    /// A stable fingerprint of the story and the rulebook.
    ///
    /// A save is only valid for the definitions that wrote it. A shelf name
    /// does not identify those definitions, because a push replaces a file
    /// under the same name. This fingerprint is FNV-1a over the compiled
    /// story and the rulebook, so it stays the same across builds and
    /// changes when either definition changes. The extension scripts join it,
    /// because they own a part of the saved state, with the `id` and the
    /// `script` of each extension. The rest of the config is not included:
    /// presentation has no effect on saved state.
    pub fn fingerprint(&self) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let ids: Vec<String> = oink_core::data::Config::from_yaml(&self.config)
            .map(|config| config.extensions)
            .unwrap_or_default()
            .into_iter()
            .flat_map(|extension| [extension.id, extension.script])
            .collect();
        let scripts = self
            .scripts
            .iter()
            .flat_map(|(path, source)| [path, source]);
        for bytes in [&self.story_json, &self.rulebook]
            .into_iter()
            .chain(&ids)
            .chain(scripts)
            .map(|text| text.as_bytes())
        {
            for byte in bytes {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
            // A separator, so two different splits of the same bytes do not
            // collide.
            hash ^= 0xff;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }

    /// Write the envelope as JSON text.
    pub fn encode(&self) -> Result<String, ArchiveError> {
        let bytes = self.content_bytes();
        if bytes > MAX_CONTENT {
            return Err(ArchiveError::TooLarge {
                bytes,
                limit: MAX_CONTENT,
            });
        }
        let images: Map<String, Value> = self
            .images
            .iter()
            .map(|(name, bytes)| (name.clone(), Value::String(B64.encode(bytes))))
            .collect();
        let mut root = Map::new();
        root.insert("format".into(), Value::String(FORMAT.into()));
        let version = if self.scripts.is_empty() {
            VERSION
        } else {
            EXTENSIONS_VERSION
        };
        root.insert("version".into(), Value::from(version));
        root.insert("title".into(), Value::String(self.title.clone()));
        root.insert("config".into(), Value::String(self.config.clone()));
        root.insert("rulebook".into(), Value::String(self.rulebook.clone()));
        root.insert("story_json".into(), Value::String(self.story_json.clone()));
        root.insert("images".into(), Value::Object(images));
        if !self.scripts.is_empty() {
            let scripts = self
                .scripts
                .iter()
                .map(|(path, source)| (path.clone(), Value::String(source.clone())))
                .collect();
            root.insert("scripts".into(), Value::Object(scripts));
        }
        let text = serde_json::to_string(&Value::Object(root))
            .map_err(|error| ArchiveError::Invalid(error.to_string()))?;
        check_archive_size(&text)?;
        Ok(text)
    }

    /// Read and validate an envelope. Checks the format and version,
    /// the required fields, every picture path, and the content limit.
    pub fn decode(text: &str) -> Result<Self, ArchiveError> {
        check_archive_size(text)?;
        let root: Value = serde_json::from_str(text)
            .map_err(|error| ArchiveError::Invalid(format!("not JSON: {error}")))?;
        let field = |name: &str| -> Result<String, ArchiveError> {
            root.get(name)
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
                .ok_or_else(|| ArchiveError::Invalid(format!("missing or empty {name}")))
        };
        if field("format")? != FORMAT {
            return Err(ArchiveError::Invalid(format!("format is not {FORMAT}")));
        }
        let version = root.get("version").and_then(Value::as_u64);
        if !matches!(version, Some(VERSION | EXTENSIONS_VERSION)) {
            return Err(ArchiveError::Invalid(format!(
                "version is not {VERSION} or {EXTENSIONS_VERSION}"
            )));
        }
        let mut scripts = BTreeMap::new();
        if version == Some(VERSION) && root.get("scripts").is_some() {
            return Err(ArchiveError::Invalid(format!(
                "a file with scripts needs version {EXTENSIONS_VERSION}"
            )));
        }
        if let Some(map) = root.get("scripts").and_then(Value::as_object) {
            for (path, source) in map {
                let source = source
                    .as_str()
                    .ok_or_else(|| ArchiveError::Invalid(format!("script {path} is not text")))?;
                scripts.insert(path.clone(), source.to_owned());
            }
        }
        let mut images = BTreeMap::new();
        if let Some(map) = root.get("images").and_then(Value::as_object) {
            for (name, value) in map {
                check_image_path(name)?;
                let encoded = value
                    .as_str()
                    .ok_or_else(|| ArchiveError::Invalid(format!("picture {name} is not text")))?;
                let bytes = B64
                    .decode(encoded)
                    .map_err(|error| ArchiveError::Invalid(format!("picture {name}: {error}")))?;
                images.insert(name.clone(), bytes);
            }
        }
        let archive = Archive {
            title: field("title")?,
            config: field("config")?,
            rulebook: field("rulebook")?,
            story_json: field("story_json")?,
            images,
            scripts,
        };
        let bytes = archive.content_bytes();
        if bytes > MAX_CONTENT {
            return Err(ArchiveError::TooLarge {
                bytes,
                limit: MAX_CONTENT,
            });
        }
        Ok(archive)
    }

    /// Build the engine from the packed parts. The story is precompiled,
    /// so this path never runs the Ink compiler.
    pub fn load(&self, seed: Option<u64>) -> Result<oink_core::Engine, Box<dyn std::error::Error>> {
        game::load_parts(
            &self.config,
            &self.rulebook,
            &Story::Json(self.story_json.clone()),
            &self.scripts,
            seed,
        )
    }
}

/// A picture path must be relative and stay inside the bundle.
fn check_image_path(name: &str) -> Result<(), ArchiveError> {
    if !crate::bundle::stays_inside(name) {
        return Err(ArchiveError::UnsafePath(name.to_owned()));
    }
    Ok(())
}

/// Reject an envelope over the serialized download limit.
fn check_archive_size(text: &str) -> Result<(), ArchiveError> {
    if text.len() > MAX_ARCHIVE {
        return Err(ArchiveError::ArchiveTooLarge {
            bytes: text.len(),
            limit: MAX_ARCHIVE,
        });
    }
    Ok(())
}

/// Collect `# image: <path>` tag values from Ink source.
///
/// Every tag goes through the engine's own tag rules, so the key may be in
/// any case, the spacing is free, and the path may contain spaces.
#[cfg(any(feature = "fs", test))]
fn scan_ink_images(text: &str, out: &mut std::collections::BTreeSet<String>) {
    use oink_core::tags::image_from_tags;
    for line in text.lines() {
        let mut rest = line;
        while let Some(at) = rest.find('#') {
            let tag = rest[at + 1..].trim();
            if let Some(path) = image_from_tags(&[tag.to_owned()]) {
                out.insert(path);
            }
            rest = &rest[at + 1..];
        }
    }
}

/// Collect image tags from compiled story JSON.
///
/// The compiler writes a tag as separate output tokens: `"#"`,
/// `"^image: art/door.png"`, `"/#"`. The `^` token is the tag body. The JSON
/// is parsed first, so an escape becomes the character it stands for and a
/// path is not cut at an escaped quote. The same engine tag rules apply.
#[cfg(any(feature = "fs", test))]
fn scan_json_images(
    text: &str,
    out: &mut std::collections::BTreeSet<String>,
) -> Result<(), serde_json::Error> {
    let value: serde_json::Value = serde_json::from_str(text)?;
    scan_json_value(&value, out);
    Ok(())
}

#[cfg(any(feature = "fs", test))]
fn scan_json_value(value: &serde_json::Value, out: &mut std::collections::BTreeSet<String>) {
    match value {
        serde_json::Value::String(text) => scan_decoded_tags(text, out),
        serde_json::Value::Array(items) => {
            for item in items {
                scan_json_value(item, out);
            }
        }
        serde_json::Value::Object(map) => {
            for item in map.values() {
                scan_json_value(item, out);
            }
        }
        _ => {}
    }
}

#[cfg(any(feature = "fs", test))]
fn scan_decoded_tags(text: &str, out: &mut std::collections::BTreeSet<String>) {
    use oink_core::tags::image_from_tags;
    let mut rest = text;
    while let Some(at) = rest.find(['#', '^']) {
        let after = &rest[at + 1..];
        if let Some(path) = image_from_tags(&[after.trim().to_owned()]) {
            out.insert(path);
        }
        rest = after;
    }
}

#[cfg(feature = "fs")]
impl Archive {
    /// Pack a bundle directory into an archive. Compiles `story.ink`
    /// when the bundle has no precompiled `story.ink.json`, and collects
    /// `cover.png` plus every picture the YAML documents and the story
    /// tags reference. A referenced picture that is missing is an error.
    pub fn pack(dir: &Path) -> Result<Self, ArchiveError> {
        use crate::bundle::{Bundle, COVER};

        let bundle = Bundle::open(dir)?;
        let story_text = match &bundle.story {
            Story::Ink(source) => source.clone(),
            Story::Json(json) => json.clone(),
        };
        let story_json = match &bundle.story {
            Story::Ink(source) => bladeink_compiler::Compiler::new()
                .compile(source)
                .map_err(|error| ArchiveError::Compile(error.to_string()))?,
            Story::Json(json) => json.clone(),
        };
        let title = serde_yaml::from_str::<serde_yaml::Value>(&bundle.config)
            .ok()
            .and_then(|config| {
                config
                    .get("title")
                    .and_then(|t| t.as_str().map(str::to_owned))
            })
            .or_else(|| {
                dir.file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| "Untitled".into());

        let mut references = std::collections::BTreeSet::new();
        if dir.join(COVER).is_file() {
            references.insert(COVER.to_owned());
        }
        for text in [&bundle.rulebook, &bundle.config] {
            if let Ok(value) = serde_yaml::from_str::<serde_yaml::Value>(text) {
                scan_yaml_images(&value, &mut references);
            }
        }
        for extension in crate::bundle::extensions(&bundle.config)? {
            references.extend(extension.pictures);
        }
        match &bundle.story {
            Story::Ink(_) => scan_ink_images(&story_text, &mut references),
            Story::Json(_) => scan_json_images(&story_text, &mut references).map_err(|error| {
                ArchiveError::Invalid(format!("the compiled story is not JSON: {error}"))
            })?,
        }

        let mut images = BTreeMap::new();
        for name in references {
            check_image_path(&name)?;
            let bytes = std::fs::read(dir.join(&name)).map_err(|source| ArchiveError::Image {
                path: name.clone(),
                source,
            })?;
            images.insert(name, bytes);
        }
        Ok(Archive {
            title,
            config: bundle.config,
            rulebook: bundle.rulebook,
            story_json,
            images,
            scripts: bundle.scripts,
        })
    }
}

/// Collect `image:` and `portrait:` string values from a YAML document,
/// at any depth: item pictures, character portraits, and mood variants.
#[cfg(feature = "fs")]
fn scan_yaml_images(value: &serde_yaml::Value, out: &mut std::collections::BTreeSet<String>) {
    match value {
        serde_yaml::Value::Mapping(map) => {
            for (key, value) in map {
                if matches!(key.as_str(), Some("image" | "portrait")) {
                    if let Some(path) = value.as_str() {
                        out.insert(path.to_owned());
                    }
                }
                scan_yaml_images(value, out);
            }
        }
        serde_yaml::Value::Sequence(items) => {
            for item in items {
                scan_yaml_images(item, out);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn archive() -> Archive {
        Archive {
            title: "Fixture".into(),
            config: "title: Fixture\n".into(),
            rulebook: "resources: {}\n".into(),
            story_json: "{}".into(),
            images: BTreeMap::from([("art/pic.png".to_owned(), vec![1, 2, 3])]),
            scripts: BTreeMap::new(),
        }
    }

    #[test]
    fn encodes_and_decodes_the_same_parts() {
        let packed = archive();
        let text = packed.encode().unwrap();
        let back = Archive::decode(&text).unwrap();
        assert_eq!(back.title, packed.title);
        assert_eq!(back.config, packed.config);
        assert_eq!(back.rulebook, packed.rulebook);
        assert_eq!(back.story_json, packed.story_json);
        assert_eq!(back.images, packed.images);
    }

    #[test]
    fn rejects_a_foreign_format_or_version() {
        let text = archive().encode().unwrap();
        let mut root: Value = serde_json::from_str(&text).unwrap();
        root["format"] = Value::String("other".into());
        let error = Archive::decode(&root.to_string()).unwrap_err();
        assert!(error.to_string().contains("format"), "{error}");

        let mut root: Value = serde_json::from_str(&text).unwrap();
        root["version"] = Value::from(EXTENSIONS_VERSION + 1);
        let error = Archive::decode(&root.to_string()).unwrap_err();
        assert!(error.to_string().contains("version"), "{error}");
    }

    #[test]
    fn rejects_missing_fields_and_bad_pictures() {
        let error = Archive::decode("not json").unwrap_err();
        assert!(matches!(error, ArchiveError::Invalid(_)), "{error}");

        let text = archive().encode().unwrap();
        let mut root: Value = serde_json::from_str(&text).unwrap();
        root["story_json"] = Value::String(String::new());
        assert!(Archive::decode(&root.to_string()).is_err());

        let mut root: Value = serde_json::from_str(&text).unwrap();
        root["images"]["art/pic.png"] = Value::String("!!!".into());
        assert!(Archive::decode(&root.to_string()).is_err());

        for path in ["../escape.png", "/absolute.png", "a/../b.png", ""] {
            let mut root: Value = serde_json::from_str(&text).unwrap();
            root["images"] = Value::Object(Map::from_iter([(
                path.to_owned(),
                Value::String(B64.encode([0])),
            )]));
            let error = Archive::decode(&root.to_string()).unwrap_err();
            assert!(matches!(error, ArchiveError::UnsafePath(_)), "{error}");
        }
    }

    #[test]
    fn decodes_an_envelope_without_pictures() {
        // A player that carries the art beside the story (the 3DS, with
        // its romfs textures) packs the demo this way: the envelope holds
        // the story without the picture bytes.
        let mut packed = archive();
        packed.images.clear();
        let back = Archive::decode(&packed.encode().unwrap()).unwrap();
        assert!(back.images.is_empty());
    }

    #[test]
    fn decodes_an_envelope_that_lacks_the_images_field() {
        // The images field is optional: an envelope that leaves it out is
        // an envelope with no pictures.
        let text = archive().encode().unwrap();
        let mut root: Value = serde_json::from_str(&text).unwrap();
        root.as_object_mut().unwrap().remove("images");
        let back = Archive::decode(&root.to_string()).unwrap();
        assert!(back.images.is_empty());
    }

    #[test]
    fn refuses_content_over_the_limit() {
        let mut packed = archive();
        packed.story_json = "x".repeat(MAX_CONTENT + 1);
        let error = packed.encode().unwrap_err();
        assert!(
            matches!(error, ArchiveError::TooLarge { limit, .. } if limit == MAX_CONTENT),
            "{error}"
        );
    }

    #[test]
    fn scans_image_tags_in_source_and_json() {
        let mut out = BTreeSet::new();
        scan_ink_images("# mode: image\n# image: art/pass.pgm\nText.\n", &mut out);
        scan_json_images(
            r##"{"tags":["#","^image: art/shrine.png","/#"]}"##,
            &mut out,
        )
        .expect("the JSON parses");
        assert_eq!(
            out,
            BTreeSet::from(["art/pass.pgm".to_owned(), "art/shrine.png".to_owned()])
        );
    }

    #[test]
    fn image_tags_follow_the_engine_rules() {
        // The engine accepts any case and any spacing, and keeps the whole
        // trimmed value, so a path with a space survives the scan.
        let mut out = BTreeSet::new();
        scan_ink_images(
            "# IMAGE: art/door.png\n  #   image:   art/my gate.png  \nText.\n",
            &mut out,
        );
        assert_eq!(
            out,
            BTreeSet::from(["art/door.png".to_owned(), "art/my gate.png".to_owned()])
        );
    }

    #[test]
    fn compiled_json_escapes_are_decoded_before_the_tag_is_read() {
        // JSON decoding comes first, so an escape is the character it names
        // and the path that reaches the file system is the readable one.
        let mut out = BTreeSet::new();
        scan_json_images(
            r##"{"tags":["#","^IMAGE: art/caf\u00e9.png","/#"]}"##,
            &mut out,
        )
        .expect("the JSON parses");
        assert_eq!(out, BTreeSet::from(["art/café.png".to_owned()]));
    }

    #[cfg(feature = "fs")]
    #[test]
    fn compiled_story_tokens_are_scanned() {
        // The compiler writes a tag as separate output tokens, not as the
        // source line: `"#"`, `"^image: art/gate.png"`, `"/#"`.
        let source = "# image: art/gate.png\nA gate.\n-> END\n";
        let json = bladeink_compiler::Compiler::new()
            .compile(source)
            .expect("the story compiles");
        assert!(
            json.contains("^image: art/gate.png"),
            "compiled tags: {json}"
        );
        let mut out = BTreeSet::new();
        scan_json_images(&json, &mut out).expect("the compiled story is JSON");
        assert_eq!(out, BTreeSet::from(["art/gate.png".to_owned()]));
    }

    #[test]
    fn the_fingerprint_covers_the_story_and_the_rulebook() {
        let base = archive();
        let fingerprint = base.fingerprint();
        assert_eq!(fingerprint, archive().fingerprint());

        let mut changed = archive();
        changed.rulebook = "resources: { focus: { max: 1 } }\n".to_owned();
        assert_ne!(fingerprint, changed.fingerprint());

        let mut changed = archive();
        changed.story_json = "{} ".to_owned();
        assert_ne!(fingerprint, changed.fingerprint());

        // Presentation does not change saved state.
        let mut changed = archive();
        changed.config = "title: Another\n".to_owned();
        assert_eq!(fingerprint, changed.fingerprint());
    }

    #[test]
    fn refuses_an_envelope_over_the_download_limit() {
        // Raw content stays at the content limit, but base64 and the
        // envelope fields push the serialized form past the download limit.
        let mut packed = archive();
        packed.title = String::new();
        packed.config = String::new();
        packed.rulebook = String::new();
        packed.story_json = String::new();
        packed.images = BTreeMap::from([("art/big.png".to_owned(), vec![1u8; MAX_CONTENT])]);
        let error = packed.encode().unwrap_err();
        assert!(
            matches!(error, ArchiveError::ArchiveTooLarge { limit, .. } if limit == MAX_ARCHIVE),
            "{error}"
        );

        let text = "x".repeat(MAX_ARCHIVE + 1);
        let error = Archive::decode(&text).unwrap_err();
        assert!(
            matches!(error, ArchiveError::ArchiveTooLarge { limit, .. } if limit == MAX_ARCHIVE),
            "{error}"
        );
    }

    #[cfg(feature = "fs")]
    #[test]
    fn scans_yaml_picture_fields_at_any_depth() {
        let value: serde_yaml::Value = serde_yaml::from_str(
            "items:\n  key: { name: Key, image: art/key.png }\nui:\n  characters:\n    k:\n      portrait: art/k.png\n      moods:\n        calm: { portrait: art/k-calm.png }\n",
        )
        .unwrap();
        let mut out = BTreeSet::new();
        scan_yaml_images(&value, &mut out);
        assert_eq!(
            out,
            BTreeSet::from([
                "art/key.png".to_owned(),
                "art/k.png".to_owned(),
                "art/k-calm.png".to_owned()
            ])
        );
    }

    #[test]
    fn only_an_archive_with_scripts_needs_a_newer_player() {
        let plain = archive();
        let root: Value = serde_json::from_str(&plain.encode().unwrap()).unwrap();
        assert_eq!(root["version"], VERSION);

        let mut extended = archive();
        extended
            .scripts
            .insert("bag.rhai".into(), "fn view(s, h) {}".into());
        let text = extended.encode().unwrap();
        let root: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(root["version"], EXTENSIONS_VERSION);
        let back = Archive::decode(&text).unwrap();
        assert_eq!(back.scripts, extended.scripts);
        assert_ne!(back.fingerprint(), plain.fingerprint());

        let mut old = root;
        old["version"] = Value::from(VERSION);
        let error = Archive::decode(&old.to_string()).unwrap_err();
        assert!(error.to_string().contains("scripts"), "{error}");
    }

    #[test]
    fn swapped_extension_ids_change_the_fingerprint() {
        let with = |first: &str, second: &str| {
            let mut extended = archive();
            extended.config.push_str(&format!(
                "extensions: [{{ id: {first}, script: a.rhai }}, {{ id: {second}, script: b.rhai }}]\n"
            ));
            extended.scripts.insert("a.rhai".into(), "fn a() {}".into());
            extended.scripts.insert("b.rhai".into(), "fn b() {}".into());
            extended.fingerprint()
        };
        assert_ne!(with("bag", "map"), with("map", "bag"));
    }

    #[cfg(not(feature = "extensions"))]
    #[test]
    fn a_player_without_extensions_refuses_the_game() {
        let mut extended = archive();
        extended
            .config
            .push_str("extensions: [{ id: bag, script: bag.rhai }]\n");
        extended.scripts.insert("bag.rhai".into(), String::new());
        extended.story_json =
            r#"{"inkVersion":21,"root":[["done",null],"done",null],"listDefs":{}}"#.into();
        let error = extended.load(None).err().unwrap().to_string();
        assert!(error.contains("extension"), "{error}");
    }

    #[cfg(feature = "fs")]
    #[test]
    fn packs_a_directory_and_the_archive_plays() {
        use oink_core::Event;

        let dir = std::env::temp_dir().join(format!("oink-archive-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("art")).unwrap();
        std::fs::write(
            dir.join(crate::bundle::CONFIG),
            include_str!("../../oink-core/tests/fixtures/config.yaml"),
        )
        .unwrap();
        std::fs::write(
            dir.join(crate::bundle::RULEBOOK),
            include_str!("../../oink-core/tests/fixtures/rulebook.yaml"),
        )
        .unwrap();
        std::fs::write(
            dir.join(crate::bundle::STORY_INK),
            include_str!("../../oink-core/tests/fixtures/story.ink"),
        )
        .unwrap();
        std::fs::write(dir.join(crate::bundle::COVER), b"cover bytes").unwrap();

        let packed = Archive::pack(&dir).unwrap();
        assert_eq!(packed.title, "Fixture");
        assert_eq!(packed.images[crate::bundle::COVER], b"cover bytes");
        assert!(!packed.story_json.is_empty());

        let back = Archive::decode(&packed.encode().unwrap()).unwrap();
        let mut engine = back.load(Some(7)).unwrap();
        assert!(matches!(engine.start().unwrap(), Event::Scene { .. }));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(feature = "fs")]
    #[test]
    fn reports_a_missing_referenced_picture() {
        let dir = std::env::temp_dir().join(format!("oink-archive-missing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(crate::bundle::CONFIG), "title: T\n").unwrap();
        std::fs::write(dir.join(crate::bundle::RULEBOOK), "resources: {}\n").unwrap();
        std::fs::write(
            dir.join(crate::bundle::STORY_INK),
            "# image: art/gone.png\nHi.\n-> END\n",
        )
        .unwrap();

        let error = Archive::pack(&dir).unwrap_err();
        assert!(
            matches!(error, ArchiveError::Image { ref path, .. } if path == "art/gone.png"),
            "{error}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

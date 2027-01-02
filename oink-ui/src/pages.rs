//! The pages that extensions draw, from `ui.pages` in `config.yaml`.

use crate::config::{BarConfig, UiConfigError};
use crate::content::View;
use serde::{de, Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// The standard pages that an extension can draw.
const DRAWABLE: [&str; 3] = ["sheet", "map", "inventory"];
/// Names of other parts of a player.
const TAKEN: [&str; 4] = ["log", "menu", "story", "picture"];
/// A small screen has no room for more buttons.
const MAX_NEW_PAGES: usize = 2;

/// The pages that extensions draw: standard pages by name, and new ones.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PagesConfig {
    extensions: BTreeMap<String, String>,
    new: Vec<NewPage>,
}

/// A page that the players do not have on their own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPage {
    pub name: String,
    pub title: String,
    pub icon: PageIcon,
}

/// The picture on the button of a new page, in a player that draws icons.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PageIcon {
    #[default]
    Book,
    Flask,
    Key,
    People,
    Quill,
    Star,
}

/// A page as written: the ID of an extension, or a block with more fields.
#[derive(Debug)]
pub(crate) struct RawPage {
    extension: String,
    title: Option<String>,
    icon: Option<PageIcon>,
}

impl<'de> Deserialize<'de> for RawPage {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Block {
            extension: String,
            title: Option<String>,
            icon: Option<PageIcon>,
        }
        struct Visitor;
        impl<'de> de::Visitor<'de> for Visitor {
            type Value = RawPage;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("the id of an extension, or a block with `extension` and `title`")
            }
            fn visit_str<E: de::Error>(self, id: &str) -> Result<RawPage, E> {
                Ok(RawPage {
                    extension: id.to_string(),
                    title: None,
                    icon: None,
                })
            }
            fn visit_map<A: de::MapAccess<'de>>(self, map: A) -> Result<RawPage, A::Error> {
                let block = Block::deserialize(de::value::MapAccessDeserializer::new(map))?;
                Ok(RawPage {
                    extension: block.extension,
                    title: block.title,
                    icon: block.icon,
                })
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

impl PagesConfig {
    pub(crate) fn resolve(
        raw: BTreeMap<String, RawPage>,
        extensions: &BTreeSet<String>,
    ) -> Result<Self, UiConfigError> {
        let mut pages = Self::default();
        for (name, page) in raw {
            if TAKEN.contains(&name.as_str()) {
                return Err(UiConfigError::PageNameTaken(name));
            }
            if !extensions.contains(&page.extension) {
                return Err(UiConfigError::UnknownExtension {
                    page: name,
                    extension: page.extension,
                });
            }
            let standard = DRAWABLE.contains(&name.as_str());
            match page.title {
                None if !standard => return Err(UiConfigError::PageTitleRequired(name)),
                Some(title) if !standard => pages.new.push(NewPage {
                    name: name.clone(),
                    title,
                    icon: page.icon.unwrap_or_default(),
                }),
                None if page.icon.is_none() => {}
                _ => return Err(UiConfigError::StandardPageFields(name)),
            }
            pages.extensions.insert(name, page.extension);
        }
        if pages.new.len() > MAX_NEW_PAGES {
            return Err(UiConfigError::TooManyPages(MAX_NEW_PAGES));
        }
        Ok(pages)
    }

    /// The extension that draws the page `name`, if one does.
    pub fn extension(&self, name: &str) -> Option<&str> {
        self.extensions.get(name).map(String::as_str)
    }

    /// Every page that an extension draws, by name.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.extensions.keys().map(String::as_str)
    }

    pub fn new_page(&self, name: &str) -> Option<&NewPage> {
        self.new.iter().find(|page| page.name == name)
    }

    /// The names that a bar can list, in the default order.
    pub(crate) fn buttons(&self) -> Vec<String> {
        let mut names: Vec<String> = BarConfig::BUTTONS.map(str::to_string).to_vec();
        let menu = names.len() - 1;
        names.splice(menu..menu, self.new.iter().map(|page| page.name.clone()));
        names
    }

    /// The page that a button name opens.
    pub fn view(&self, name: &str) -> Option<View> {
        match name {
            "sheet" => Some(View::Sheet),
            "map" => Some(View::Map),
            "inventory" => Some(View::Inventory),
            "log" => Some(View::Log),
            "menu" => Some(View::Menu),
            _ => self
                .new
                .iter()
                .position(|page| page.name == name)
                .map(View::New),
        }
    }

    /// The name of a page in the `ui` block.
    pub fn name(&self, view: View) -> &str {
        match view {
            View::Reader => "",
            View::Sheet => "sheet",
            View::Map => "map",
            View::Inventory => "inventory",
            View::Log => "log",
            View::Menu => "menu",
            View::New(index) => self.new.get(index).map_or("", |page| page.name.as_str()),
        }
    }

    /// The title of a page, which is also the label of its button.
    pub fn title(&self, view: View) -> &str {
        match view {
            View::Reader => "",
            View::Sheet => "Sheet",
            View::Map => "Map",
            View::Inventory => "Inventory",
            View::Log => "Log",
            View::Menu => "Menu",
            View::New(index) => self.new.get(index).map_or("", |page| page.title.as_str()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::UiConfig;

    fn pages(ui: &str) -> Result<UiConfig, String> {
        let yaml = format!(
            "extensions: [{{ id: bag, script: bag.rhai }}, {{ id: spells, script: s.rhai }}]\nui:\n{ui}"
        );
        UiConfig::from_config(&yaml).map_err(|error| error.to_string())
    }

    #[test]
    fn an_extension_draws_a_standard_page_and_a_new_one() {
        let ui = pages(
            "  pages:\n    inventory: bag\n    magic: { extension: spells, title: Spells, icon: star }\n",
        )
        .unwrap();
        assert_eq!(ui.pages.extension("inventory"), Some("bag"));
        assert_eq!(ui.pages.extension("sheet"), None);
        let view = ui.pages.view("magic").unwrap();
        assert_eq!(ui.pages.title(view), "Spells");
        assert_eq!(ui.pages.name(view), "magic");
        assert_eq!(ui.pages.new_page("magic").unwrap().icon, PageIcon::Star);
        assert_eq!(
            ui.bottom_bar.buttons,
            ["sheet", "map", "inventory", "log", "magic", "menu"]
        );
    }

    #[test]
    fn a_wrong_page_reports_its_problem() {
        for (ui, problem) in [
            ("  pages: { inventory: sack }", "unknown extension `sack`"),
            ("  pages: { magic: spells }", "needs a title"),
            ("  pages: { log: bag }", "`log`"),
            ("  pages: { sheet: { extension: bag, title: Me } }", "takes only"),
            ("  pages: { magic: { extension: spells, title: S, colour: red } }", "colour"),
            ("  pages: { magic: { extension: spells, title: S, icon: skull } }", "skull"),
            (
                "  pages: { a: { extension: bag, title: A }, b: { extension: bag, title: B }, c: { extension: bag, title: C } }",
                "at most 2",
            ),
            ("  top_bar: { buttons: [magic] }", "unknown button `magic`"),
        ] {
            let error = pages(ui).unwrap_err();
            assert!(error.contains(problem), "{problem}: {error}");
        }
    }
}

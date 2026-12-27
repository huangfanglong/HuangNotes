//! Choices for this device. Changes are stored a moment later.

use huangnotes_base::api::{self, Result};
use huangnotes_base::face::Face;
use huangnotes_base::look::{Look, Measure, Paragraphs};
use huangnotes_base::tasks::{Timer, ms, spawn};
use huangnotes_base::theme::Accent;
use huangnotes_base::{Window, with};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::state::library::ROOT;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scheme {
    #[default]
    System,
    Light,
    Dark,
}

/// Where the first line of a paragraph is indented. Elsewhere there is space between
/// paragraphs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Indent {
    #[default]
    Books,
    Everywhere,
    Nowhere,
}

/// What typed quotation marks become.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quotes {
    #[default]
    Curly,
    German,
    French,
    Cjk,
    Straight,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AsideTab {
    #[default]
    Details,
    Links,
    History,
    Comments,
}

/// The names are those under which older versions of the app store them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub theme: Scheme,
    pub accent: Accent,
    /// The one choice that goes along to other devices, together with the font.
    pub face: Face,
    /// Size of the manuscript in pixels.
    #[serde(serialize_with = "short")]
    pub size: f32,
    #[serde(serialize_with = "short")]
    pub leading: f32,
    #[serde(with = "measure")]
    pub measure: Measure,
    pub indent: Indent,
    pub justify: bool,
    pub quotes: Quotes,
    pub dashes: bool,
    pub spelling: bool,
    /// Dims everything but the paragraph being written.
    pub dim: bool,
    /// Keeps the line being written at the same height.
    pub typewriter: bool,
    /// Words a day, or 0.
    pub daily_goal: u32,
    #[serde(serialize_with = "short")]
    pub sidebar_width: f32,
    pub sidebar: bool,
    pub aside: bool,
    pub aside_tab: AsideTab,
    /// Lines of the tree, by the ids from the top down.
    pub unfolded: Vec<String>,
    /// The note the tree is narrowed to, or `root`.
    pub shelf: String,
    /// The notes in the tabs, and which tab is in front.
    pub tabs: Vec<String>,
    pub tab: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Scheme::System,
            accent: Accent::Pine,
            face: Face::default(),
            size: 19.0,
            leading: 1.7,
            measure: Measure::Characters(66.0),
            indent: Indent::Books,
            justify: false,
            quotes: Quotes::Curly,
            dashes: true,
            spelling: true,
            dim: false,
            typewriter: false,
            daily_goal: 0,
            sidebar_width: 276.0,
            sidebar: true,
            aside: false,
            aside_tab: AsideTab::Details,
            unfolded: Vec::new(),
            shelf: ROOT.into(),
            tabs: Vec::new(),
            tab: 0,
        }
    }
}

/// Without the digits that only come from the way numbers are kept here.
fn short<S: serde::Serializer>(n: &f32, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_f64((f64::from(*n) * 1000.0).round() / 1000.0)
}

mod measure {
    use huangnotes_base::look::Measure;
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use serde_json::Value;

    pub fn serialize<S: Serializer>(measure: &Measure, s: S) -> Result<S::Ok, S::Error> {
        measure.write().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Measure, D::Error> {
        Measure::read(&Value::deserialize(d)?).ok_or_else(|| D::Error::custom("no width of a page"))
    }
}

impl Settings {
    /// What was stored, as far as this version can make sense of it. Settings of an older
    /// version that are no longer in use are dropped.
    pub fn read(saved: &Value) -> Self {
        let mut good = Self::default();
        let (Some(saved), Ok(mut all)) = (saved.as_object(), serde_json::to_value(&good)) else { return good };
        let known = saved.iter().filter(|(name, _)| all.get(name.as_str()).is_some()).collect::<Vec<_>>();
        let mut whole = all.clone();
        known.iter().for_each(|(name, value)| whole[name.as_str()] = (*value).clone());
        if let Ok(settings) = serde_json::from_value(whole) {
            return settings;
        }
        for (name, value) in known {
            let before = std::mem::replace(&mut all[name.as_str()], value.clone());
            match serde_json::from_value(all.clone()) {
                Ok(settings) => good = settings,
                Err(_) => all[name.as_str()] = before,
            }
        }
        good
    }

    /// How a text of this kind is set, unless the note says otherwise.
    pub fn look(&self, in_book: bool) -> Look {
        let indented = self.indent == Indent::Everywhere || (self.indent == Indent::Books && in_book);
        Look {
            face: self.face.clone(),
            size: self.size,
            leading: self.leading,
            measure: self.measure,
            paragraphs: if indented { Paragraphs::Indent } else { Paragraphs::Space },
            justify: self.justify,
            spelling: self.spelling,
        }
    }
}

/// The settings in the window.
#[derive(Default)]
pub struct Choices {
    pub all: Settings,
    later: Timer,
    unsaved: bool,
}

pub fn settings(w: &Window) -> &Settings {
    &w.the::<Choices>().all
}

pub fn change(w: &mut Window, change: impl FnOnce(&mut Settings)) {
    let choices = w.the_mut::<Choices>();
    change(&mut choices.all);
    choices.unsaved = true;
    choices.later.set(ms(400), async {
        // It is tried again with the next change, and before the window closes.
        let _ = flush().await;
    });
}

pub async fn load() -> Result<()> {
    let saved: Value = api::call("local.get", json!({ "key": "interface" })).await?;
    with(move |w, _| w.the_mut::<Choices>().all = Settings::read(&saved)).await;
    follow_face().await
}

/// Takes the typeface that was chosen last on any device.
pub async fn follow_face() -> Result<()> {
    let chosen: Value = api::call("setting.get", json!({ "key": "typeface" })).await?;
    if let Some(face) = Face::read(&chosen) {
        with(move |w, _| w.the_mut::<Choices>().all.face = face).await;
    }
    Ok(())
}

/// Chooses the typeface of all texts, also for the other devices.
pub async fn set_face(face: Face) -> Result<()> {
    let value = face.write();
    with(move |w, _| change(w, |all| all.face = face)).await;
    api::tell("setting.set", json!({ "key": "typeface", "value": value })).await
}

/// Stores what has changed. Resolves when it is stored.
pub async fn flush() -> Result<()> {
    let value = with(|w, _| {
        let choices = w.the_mut::<Choices>();
        choices.later.stop();
        std::mem::take(&mut choices.unsaved).then(|| choices.all.clone())
    })
    .await;
    let Some(value) = value else { return Ok(()) };
    let done = api::tell("local.set", json!({ "key": "interface", "value": value })).await;
    if done.is_err() {
        with(|w, _| w.the_mut::<Choices>().unsaved = true).await;
    }
    done
}

/// Does it beside everything else.
pub fn flush_soon() {
    spawn(async {
        let _ = flush().await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_of_the_old_version_are_understood() {
        let saved = json!({
            "theme": "dark", "accent": "ink", "face": "garamond", "size": 23, "leading": 1.55, "measure": "full",
            "indent": "nowhere", "justify": true, "quotes": "german", "dailyGoal": 500, "sidebarWidth": 301.5,
            "aside": true, "asideTab": "history", "unfolded": ["root/a", "root/a/b"], "shelf": "root", "tabs": ["a"], "tab": 0,
            "gone": 1,
        });
        let all = Settings::read(&saved);
        assert_eq!((all.theme, all.accent, all.face.name()), (Scheme::Dark, Accent::Ink, "EB Garamond"));
        assert_eq!((all.size, all.leading, all.measure), (23.0, 1.55, Measure::Full));
        assert_eq!((all.quotes, all.daily_goal, all.sidebar_width), (Quotes::German, 500, 301.5));
        assert_eq!((all.aside_tab, all.unfolded.len(), all.dashes), (AsideTab::History, 2, true));
        let written = serde_json::to_value(&all).unwrap();
        assert_eq!(
            (&written["leading"], &written["measure"], &written["asideTab"]),
            (&json!(1.55), &json!("full"), &json!("history"))
        );
        assert!(written.get("gone").is_none());
    }

    #[test]
    fn one_setting_that_makes_no_sense_leaves_the_others_alone() {
        let all =
            Settings::read(&json!({ "theme": "purple", "size": 21, "measure": "wide", "tabs": 4, "sidebar": false }));
        assert_eq!((all.theme, all.size, all.measure), (Scheme::System, 21.0, Measure::Characters(66.0)));
        assert_eq!((all.tabs.len(), all.sidebar), (0, false));
        assert_eq!(Settings::read(&Value::Null), Settings::default());
    }

    #[test]
    fn books_are_indented_as_chosen() {
        let mut all = Settings::default();
        let paragraphs = |all: &Settings| [true, false].map(|in_book| all.look(in_book).paragraphs);
        assert_eq!(paragraphs(&all), [Paragraphs::Indent, Paragraphs::Space]);
        all.indent = Indent::Everywhere;
        assert_eq!(paragraphs(&all), [Paragraphs::Indent; 2]);
        all.indent = Indent::Nowhere;
        assert_eq!(paragraphs(&all), [Paragraphs::Space; 2]);
    }
}

//! The install's language (Configurações > Geral). Every text a person sees is
//! written in the three languages side by side; the server answers in the
//! language of the install.

use std::borrow::Cow;
use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

use crate::state::AppState;

/// Setting that holds the language: "pt", "en" or "es".
pub const SETTING: &str = "language";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Pt,
    En,
    Es,
}

impl Lang {
    pub fn parse(s: &str) -> Option<Lang> {
        match s {
            "pt" => Some(Lang::Pt),
            "en" => Some(Lang::En),
            "es" => Some(Lang::Es),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::Pt => "pt",
            Lang::En => "en",
            Lang::Es => "es",
        }
    }
}

/// One text in the three languages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    pub pt: Cow<'static, str>,
    pub en: Cow<'static, str>,
    pub es: Cow<'static, str>,
}

impl Text {
    pub const fn new(pt: &'static str, en: &'static str, es: &'static str) -> Text {
        Text { pt: Cow::Borrowed(pt), en: Cow::Borrowed(en), es: Cow::Borrowed(es) }
    }

    pub fn owned(pt: String, en: String, es: String) -> Text {
        Text { pt: Cow::Owned(pt), en: Cow::Owned(en), es: Cow::Owned(es) }
    }

    /// The same text in every language: names, or messages from other programs.
    pub fn same(s: impl Into<String>) -> Text {
        let s = s.into();
        Text::owned(s.clone(), s.clone(), s)
    }

    pub fn get(&self, lang: Lang) -> &str {
        match lang {
            Lang::Pt => &self.pt,
            Lang::En => &self.en,
            Lang::Es => &self.es,
        }
    }
}

/// A [`Text`] carried inside an `anyhow::Error`, for failures a person reads.
#[derive(Debug)]
pub struct Msg(pub Text);

impl std::fmt::Display for Msg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.pt)
    }
}

impl std::error::Error for Msg {}

/// The message of an error: its [`Msg`] when it has one, otherwise the error
/// as it is (messages from other programs are not translated).
pub fn text_of(e: &anyhow::Error) -> Text {
    e.chain().find_map(|c| c.downcast_ref::<Msg>()).map(|m| m.0.clone()).unwrap_or_else(|| Text::same(format!("{e:#}")))
}

/// What failed on start, so the Windows tray can say how to fix it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartKind {
    Panel,
    Dns,
}

/// A start failure: its kind, and the message in the three languages.
#[derive(Debug)]
pub struct StartError {
    pub kind: StartKind,
    pub text: Text,
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text.pt)
    }
}

impl std::error::Error for StartError {}

/// `tx!("{n} sites", "{n} sites", "{n} sitios")`: a [`Text`] built with `format!`.
#[macro_export]
macro_rules! tx {
    ($pt:literal, $en:literal, $es:literal $(, $arg:expr)* $(,)?) => {
        $crate::i18n::Text::owned(format!($pt $(, $arg)*), format!($en $(, $arg)*), format!($es $(, $arg)*))
    };
}

/// The language in memory. Starts in English, the language of an install
/// that has not chosen one yet.
pub struct LangCell(AtomicU8);

impl Default for LangCell {
    fn default() -> Self {
        LangCell(AtomicU8::new(Lang::En as u8))
    }
}

impl LangCell {
    pub fn get(&self) -> Lang {
        match self.0.load(Ordering::Relaxed) {
            x if x == Lang::Pt as u8 => Lang::Pt,
            x if x == Lang::Es as u8 => Lang::Es,
            _ => Lang::En,
        }
    }

    pub fn set(&self, lang: Lang) {
        self.0.store(lang as u8, Ordering::Relaxed);
    }
}

/// The saved language, or `None` when the install has not chosen one.
pub async fn saved(state: &AppState) -> anyhow::Result<Option<Lang>> {
    Ok(state.db.setting_get::<String>(SETTING).await?.as_deref().and_then(Lang::parse))
}

/// Reads the saved language into memory (English when there is none).
pub async fn load_lang(state: &AppState) -> anyhow::Result<()> {
    state.lang.set(saved(state).await?.unwrap_or(Lang::En));
    Ok(())
}

/// Saves the language and starts using it.
pub async fn save_lang(state: &AppState, lang: Lang) -> anyhow::Result<()> {
    state.db.setting_set(SETTING, &lang.code()).await?;
    state.lang.set(lang);
    Ok(())
}

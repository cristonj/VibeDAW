//! Interface strings only. Keep song data, tool identifiers, and automation names stable.
use serde::{Deserialize, Serialize};
use std::{cell::Cell, sync::LazyLock};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) enum Language {
    English,
    Spanish,
    Chinese,
    #[default]
    #[serde(other)]
    System,
}

fn resolve(tags: impl IntoIterator<Item = String>) -> Language {
    for tag in tags {
        let tag = tag.to_ascii_lowercase().replace('_', "-");
        match tag.split(['-', '.']).next() {
            Some("en") => return Language::English,
            Some("es") => return Language::Spanish,
            Some("zh")
                if !tag.contains("-hant")
                    && !["-tw", "-hk", "-mo"].iter().any(|s| tag.contains(s)) =>
            {
                return Language::Chinese;
            }
            _ => {}
        }
    }
    Language::English
}

static DEVICE: LazyLock<Language> = LazyLock::new(|| resolve(sys_locale::get_locales()));
static CATALOG: LazyLock<serde_json::Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../mobile/app/src/languages.json"))
        .expect("interface catalog")
});
thread_local! { static CURRENT: Cell<Language> = const { Cell::new(Language::English) }; }

pub(crate) fn select(language: Language) {
    CURRENT.set(if language == Language::System && !cfg!(test) {
        *DEVICE
    } else {
        language
    });
}

pub(crate) fn tr(source: &str) -> &str {
    let key = match CURRENT.get() {
        Language::Spanish => "es",
        Language::Chinese => "zh-Hans",
        _ => return source,
    };
    CATALOG[source][key].as_str().unwrap_or(source)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn locale_order_and_script_are_respected() {
        for (tags, language) in [
            (["zh-Hant", "es-MX"], Language::Spanish),
            (["en_GB", "es"], Language::English),
            (["fr", "zh_CN.UTF-8"], Language::Chinese),
            (["zh-TW", "de"], Language::English),
        ] {
            assert_eq!(resolve(tags.map(String::from)), language);
        }
        select(Language::Chinese);
        assert_eq!(tr("Note Chain"), "音符处理链");
        select(Language::Spanish);
        assert_eq!(tr("Note Chain"), "Cadena de notas");
        assert_eq!(tr("No translation yet"), "No translation yet");
    }
}

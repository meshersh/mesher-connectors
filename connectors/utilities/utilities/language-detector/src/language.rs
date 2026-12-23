// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The 70 languages: their codes and names, and reading them from a call.

use mesher_sdk::ConnectorError;
use whatlang::Lang;

/// Other codes and names agents write for a language: macrolanguages,
/// bibliographic and retired codes, and common names.
const ALIASES: &[(&str, Lang)] = &[
    ("zho", Lang::Cmn),
    ("chi", Lang::Cmn),
    ("mandarin", Lang::Cmn),
    ("no", Lang::Nob),
    ("nor", Lang::Nob),
    ("norwegian", Lang::Nob),
    ("bokmal", Lang::Nob),
    ("fas", Lang::Pes),
    ("per", Lang::Pes),
    ("farsi", Lang::Pes),
    ("fil", Lang::Tgl),
    ("filipino", Lang::Tgl),
    ("ger", Lang::Deu),
    ("fre", Lang::Fra),
    ("dut", Lang::Nld),
    ("cze", Lang::Ces),
    ("gre", Lang::Ell),
    ("rum", Lang::Ron),
    ("slo", Lang::Slk),
    ("iw", Lang::Heb),
    ("in", Lang::Ind),
    ("ji", Lang::Yid),
    ("oriya", Lang::Ori),
    ("slovene", Lang::Slv),
];

/// A language's ISO 639-1 code and its English name.
pub fn code_and_name(lang: Lang) -> (&'static str, &'static str) {
    match lang {
        Lang::Epo => ("eo", "Esperanto"),
        Lang::Eng => ("en", "English"),
        Lang::Rus => ("ru", "Russian"),
        Lang::Cmn => ("zh", "Chinese"),
        Lang::Spa => ("es", "Spanish"),
        Lang::Por => ("pt", "Portuguese"),
        Lang::Ita => ("it", "Italian"),
        Lang::Ben => ("bn", "Bengali"),
        Lang::Fra => ("fr", "French"),
        Lang::Deu => ("de", "German"),
        Lang::Ukr => ("uk", "Ukrainian"),
        Lang::Kat => ("ka", "Georgian"),
        Lang::Ara => ("ar", "Arabic"),
        Lang::Hin => ("hi", "Hindi"),
        Lang::Jpn => ("ja", "Japanese"),
        Lang::Heb => ("he", "Hebrew"),
        Lang::Yid => ("yi", "Yiddish"),
        Lang::Pol => ("pl", "Polish"),
        Lang::Amh => ("am", "Amharic"),
        Lang::Jav => ("jv", "Javanese"),
        Lang::Kor => ("ko", "Korean"),
        Lang::Nob => ("nb", "Norwegian Bokmål"),
        Lang::Dan => ("da", "Danish"),
        Lang::Swe => ("sv", "Swedish"),
        Lang::Fin => ("fi", "Finnish"),
        Lang::Tur => ("tr", "Turkish"),
        Lang::Nld => ("nl", "Dutch"),
        Lang::Hun => ("hu", "Hungarian"),
        Lang::Ces => ("cs", "Czech"),
        Lang::Ell => ("el", "Greek"),
        Lang::Bul => ("bg", "Bulgarian"),
        Lang::Bel => ("be", "Belarusian"),
        Lang::Mar => ("mr", "Marathi"),
        Lang::Kan => ("kn", "Kannada"),
        Lang::Ron => ("ro", "Romanian"),
        Lang::Slv => ("sl", "Slovenian"),
        Lang::Hrv => ("hr", "Croatian"),
        Lang::Srp => ("sr", "Serbian"),
        Lang::Mkd => ("mk", "Macedonian"),
        Lang::Lit => ("lt", "Lithuanian"),
        Lang::Lav => ("lv", "Latvian"),
        Lang::Est => ("et", "Estonian"),
        Lang::Tam => ("ta", "Tamil"),
        Lang::Vie => ("vi", "Vietnamese"),
        Lang::Urd => ("ur", "Urdu"),
        Lang::Tha => ("th", "Thai"),
        Lang::Guj => ("gu", "Gujarati"),
        Lang::Uzb => ("uz", "Uzbek"),
        Lang::Pan => ("pa", "Punjabi"),
        Lang::Aze => ("az", "Azerbaijani"),
        Lang::Ind => ("id", "Indonesian"),
        Lang::Tel => ("te", "Telugu"),
        Lang::Pes => ("fa", "Persian"),
        Lang::Mal => ("ml", "Malayalam"),
        Lang::Ori => ("or", "Odia"),
        Lang::Mya => ("my", "Burmese"),
        Lang::Nep => ("ne", "Nepali"),
        Lang::Sin => ("si", "Sinhala"),
        Lang::Khm => ("km", "Khmer"),
        Lang::Tuk => ("tk", "Turkmen"),
        Lang::Aka => ("ak", "Akan"),
        Lang::Zul => ("zu", "Zulu"),
        Lang::Sna => ("sn", "Shona"),
        Lang::Afr => ("af", "Afrikaans"),
        Lang::Lat => ("la", "Latin"),
        Lang::Slk => ("sk", "Slovak"),
        Lang::Cat => ("ca", "Catalan"),
        Lang::Tgl => ("tl", "Tagalog"),
        Lang::Hye => ("hy", "Armenian"),
        Lang::Cym => ("cy", "Welsh"),
    }
}

/// The language `text` names: an ISO 639-1 or 639-3 code, a tag that starts
/// with one (`pt-BR`, `zh_TW`) or an English name, in any case.
fn parse(text: &str) -> Option<Lang> {
    let text = text.trim().to_lowercase();
    let code = text.split(['-', '_']).next().unwrap_or_default();
    Lang::all()
        .iter()
        .copied()
        .find(|lang| {
            let (short, name) = code_and_name(*lang);
            code == short || code == lang.code() || text == name.to_lowercase()
        })
        .or_else(|| {
            let alias = ALIASES.iter().find(|(alias, _)| code == *alias);
            alias.map(|(_, lang)| *lang)
        })
}

/// The languages a call allows; none when it does not say.
///
/// # Errors
///
/// An empty list, or languages the connector does not know (all of them are
/// named, with the codes it does know).
pub fn parse_all(names: Option<&[String]>) -> Result<Option<Vec<Lang>>, ConnectorError> {
    let Some(names) = names else {
        return Ok(None);
    };
    if names.is_empty() {
        return Err(ConnectorError::InvalidInput(
            "languages is empty: leave it out to consider every language".into(),
        ));
    }
    let mut known = Vec::with_capacity(names.len());
    let mut unknown = Vec::new();
    for name in names {
        match parse(name) {
            Some(lang) => known.push(lang),
            None => unknown.push(format!("{name:?}")),
        }
    }
    if unknown.is_empty() {
        return Ok(Some(known));
    }
    let mut codes: Vec<&str> = Lang::all().iter().map(|l| code_and_name(*l).0).collect();
    codes.sort_unstable();
    Err(ConnectorError::InvalidInput(format!(
        "languages: {} not known; the languages are {}",
        unknown.join(", "),
        codes.join(", ")
    )))
}

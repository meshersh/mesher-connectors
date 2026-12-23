// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The likely languages of a text, with a probability each.
//!
//! `whatlang` finds the script most of the letters are in. A script one
//! language uses settles it. For a script several use (Latin, Cyrillic,
//! Arabic, Devanagari, Hebrew) `whatlang` scores each language from 0 to 1 by
//! its letters and trigrams, and `whichlang` votes for one of the 16 languages
//! it knows, which is more accurate on short texts in those. The two become
//! probabilities with a softmax over
//! `SHARPNESS * score * trigrams ^ GROWTH + (VOTE if whichlang agrees)`: the
//! more trigrams a text has, the more a lead in score says.
//!
//! The three constants minimise the log loss on about 23,000 sentences in 48
//! languages from Tatoeba (none of which is in this repository). On as many
//! sentences left out of the fit, a first language given 0.65 was right 62%
//! of the time, 0.85 83% and 0.98 98%. They fit the pinned versions of both
//! crates: fit them again before changing either.

use whatlang::dev::{RawLangInfo, raw_detect};
use whatlang::{Lang, Script};

/// The characters read of a text: more do not change the answer.
const READ_CHARS: usize = 10_000;
/// How much a lead in `whatlang`'s score counts.
const SHARPNESS: f64 = 6.0;
/// How that grows with the number of distinct trigrams.
const GROWTH: f64 = 0.8;
/// What `whichlang`'s vote adds.
const VOTE: f64 = 0.8;
/// The share of the likelier of Chinese and Japanese when the kana in a text
/// of Han characters settle which: a short Japanese text may have none.
const HAN_CLEAR: f64 = 0.95;
/// That share when the few kana in it do not.
const HAN_UNCLEAR: f64 = 0.6;

/// What a text is written in.
#[derive(Debug, Default, PartialEq)]
pub struct Guess {
    /// The script most of its letters are in; none when it has no letters.
    pub script: Option<String>,
    /// Its likely languages, likeliest first, with probabilities rounded to
    /// 3 decimals; those that round to 0 are left out.
    pub languages: Vec<(Lang, f64)>,
}

/// The likely languages of `text`, of `allowed` only when it names some.
pub fn detect(text: &str, allowed: Option<&[Lang]>) -> Guess {
    let text = words(text);
    let info = raw_detect(&text);
    let Some(found) = info.lang_info else {
        return Guess::default();
    };
    let mut weights = match found {
        RawLangInfo::OneScript(lang) => vec![(lang, 1.0)],
        RawLangInfo::Mandarin(_) => han(&text),
        RawLangInfo::MultiScript(raw) => {
            // Fewer than 2^53 trigrams: at most 600 are kept.
            #[expect(clippy::cast_precision_loss, reason = "at most 600")]
            let trigrams = raw.trigram_raw_outcome.trigrams_count as f64;
            let vote = Lang::from_code(whichlang::detect_language(&text).three_letter_code());
            let lead = SHARPNESS * trigrams.powf(GROWTH);
            let best = raw.scores.first().map_or(0.0, |(_, score)| *score);
            (raw.scores.into_iter())
                .map(|(lang, score)| {
                    let voted = if vote == Some(lang) { VOTE } else { 0.0 };
                    (lang, lead.mul_add(score - best, voted).exp())
                })
                .collect()
        }
    };
    if let Some(allowed) = allowed {
        weights.retain(|(lang, _)| allowed.contains(lang));
    }
    Guess {
        script: info.script_info.counters.first().map(|(s, _)| script(*s)),
        languages: shares(weights),
    }
}

/// `weights` as probabilities that add up to 1, likeliest first (then by
/// code), without those that round to 0.
fn shares(mut weights: Vec<(Lang, f64)>) -> Vec<(Lang, f64)> {
    let total: f64 = weights.iter().map(|(_, weight)| weight).sum();
    for (_, weight) in &mut weights {
        *weight = (*weight / total * 1000.0).round() / 1000.0;
    }
    weights.retain(|(_, share)| *share > 0.0);
    weights.sort_by(|a, b| (b.1.total_cmp(&a.1)).then_with(|| a.0.code().cmp(b.0.code())));
    weights
}

/// Chinese and Japanese, for a text mostly in Han characters: `whatlang` tells
/// them apart by the share of kana.
fn han(text: &str) -> Vec<(Lang, f64)> {
    let (first, confidence) =
        whatlang::detect(text).map_or((Lang::Cmn, 1.0), |info| (info.lang(), info.confidence()));
    let second = if first == Lang::Cmn {
        Lang::Jpn
    } else {
        Lang::Cmn
    };
    let share = if confidence < 1.0 {
        HAN_UNCLEAR
    } else {
        HAN_CLEAR
    };
    vec![(first, share), (second, 1.0 - share)]
}

/// The start of `text` without what is in no language: web and email
/// addresses and @handles. They are dropped as runs of ASCII, so an address
/// written against a word of another script leaves that word.
fn words(text: &str) -> String {
    let mut kept = String::new();
    let mut run = String::new();
    for c in text.chars().take(READ_CHARS) {
        if c.is_ascii_graphic() {
            run.push(c);
        } else {
            keep(&mut kept, &mut run);
            kept.push(c);
        }
    }
    keep(&mut kept, &mut run);
    kept
}

/// Moves `run` to `kept`, or drops it when it is an address or a handle.
fn keep(kept: &mut String, run: &mut String) {
    if !(run.contains("://") || run.starts_with("www.") || run.contains('@')) {
        kept.push_str(run);
    }
    run.clear();
}

/// A script's Unicode name, where `whatlang` has another.
fn script(script: Script) -> String {
    match script {
        Script::Mandarin => "Han",
        _ => script.name(),
    }
    .to_owned()
}

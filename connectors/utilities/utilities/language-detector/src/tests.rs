// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::{Value, json};

use super::*;

/// One sentence in each of many languages, by ISO 639-1 code.
const SENTENCES: &[(&str, &str)] = &[
    (
        "en",
        "The train to the airport leaves every twenty minutes.",
    ),
    ("de", "Der Zug zum Flughafen fährt alle zwanzig Minuten ab."),
    (
        "fr",
        "Le train pour l'aéroport part toutes les vingt minutes.",
    ),
    ("es", "El tren al aeropuerto sale cada veinte minutos."),
    (
        "pt",
        "O trem para o aeroporto não sai a cada vinte minutos.",
    ),
    ("it", "Il treno per l'aeroporto parte ogni venti minuti."),
    (
        "nl",
        "Kunt u mij vertellen hoe laat de volgende trein naar het vliegveld vertrekt?",
    ),
    ("sv", "Tåget till flygplatsen avgår var tjugonde minut."),
    (
        "fi",
        "Voisitteko kertoa, mihin aikaan seuraava juna lentokentälle lähtee?",
    ),
    ("pl", "Pociąg na lotnisko odjeżdża co dwadzieścia minut."),
    (
        "hu",
        "Meg tudná mondani, hogy mikor indul a következő vonat a repülőtérre?",
    ),
    (
        "tr",
        "Havaalanına giden tren her yirmi dakikada bir kalkıyor.",
    ),
    ("vi", "Tàu đến sân bay khởi hành hai mươi phút một chuyến."),
    ("ru", "Поезд в аэропорт отправляется каждые двадцать минут."),
    (
        "uk",
        "Потяг до аеропорту відправляється кожні двадцять хвилин.",
    ),
    ("ar", "يغادر القطار إلى المطار كل عشرين دقيقة."),
    ("fa", "قطار فرودگاه هر بیست دقیقه یک بار حرکت می‌کند."),
    ("hi", "हवाई अड्डे के लिए ट्रेन हर बीस मिनट में चलती है।"),
    ("he", "הרכבת לשדה התעופה יוצאת כל עשרים דקות."),
    ("el", "Το τρένο για το αεροδρόμιο φεύγει κάθε είκοσι λεπτά."),
    ("th", "รถไฟไปสนามบินออกทุกยี่สิบนาที"),
    ("ko", "공항으로 가는 기차는 이십 분마다 출발합니다."),
    ("ja", "空港行きの電車は二十分ごとに出発します。"),
    ("zh", "开往机场的火车每二十分钟一班。"),
];

fn call(tool: &str, body: &Value) -> Result<ToolResponse, ConnectorError> {
    LanguageDetector::call_tool(ToolRequest {
        tool: tool.into(),
        body: body.to_string(),
        ..ToolRequest::default()
    })
}

/// The structured answer of a call that succeeds.
fn ok(tool: &str, body: &Value) -> Value {
    let answer = call(tool, body).expect("an answer");
    assert!(!answer.is_error, "{answer:?}");
    serde_json::from_str(answer.structured.as_deref().expect("structured content")).unwrap()
}

/// `tool` refuses `body` as invalid input, saying `part`.
fn refused(tool: &str, body: &Value, part: &str) {
    let error = format!("{:?}", call(tool, body).expect_err("a refusal"));
    assert!(error.starts_with("InvalidInput"), "{error}");
    assert!(error.contains(part), "{tool} {body}: {error}");
}

/// The codes `detectLanguage` ranks for `body`.
fn codes(body: &Value) -> Vec<String> {
    let answer = ok("detectLanguage", body);
    let ranked = answer["languages"].as_array().unwrap();
    (ranked.iter())
        .map(|entry| entry["code"].as_str().unwrap().to_owned())
        .collect()
}

fn manifest() -> Value {
    serde_json::from_str(include_str!("../manifest.json")).unwrap()
}

/// Every example input of the manifest with its example output.
fn examples() -> Vec<(String, Value, Value)> {
    let manifest = manifest();
    let mut all = Vec::new();
    for tool in manifest["tools"].as_array().unwrap() {
        let inputs = tool["inputSchema"]["examples"].as_array().unwrap();
        let outputs = tool["outputSchema"]["examples"].as_array().unwrap();
        assert_eq!(inputs.len(), outputs.len());
        for (input, output) in inputs.iter().zip(outputs) {
            let name = tool["name"].as_str().unwrap().to_owned();
            all.push((name, input.clone(), output.clone()));
        }
    }
    all
}

#[test]
fn the_manifests_examples_are_what_the_tools_answer() {
    let skill = include_str!("../skills/language-detection/SKILL.md");
    for (tool, input, output) in examples() {
        assert_eq!(ok(&tool, &input), output, "{tool} {input}");
        let shown = serde_json::to_string_pretty(&output).unwrap();
        assert!(skill.contains(&shown), "the skill shows {tool} {input}");
    }
}

#[test]
#[ignore = "writes the examples' outputs to $LANGUAGE_DETECTOR_OUTPUTS"]
fn write_example_outputs() {
    let mut outputs = serde_json::Map::new();
    for (tool, input, _) in examples() {
        let answers = outputs.entry(tool.clone()).or_insert_with(|| json!([]));
        answers.as_array_mut().unwrap().push(ok(&tool, &input));
    }
    let path = std::env::var("LANGUAGE_DETECTOR_OUTPUTS").unwrap();
    std::fs::write(path, Value::from(outputs).to_string()).unwrap();
}

#[test]
fn a_sentence_is_given_its_language_reliably() {
    for (code, text) in SENTENCES {
        let answer = ok("detectLanguage", &json!({ "text": text }));
        assert_eq!(answer["languages"][0]["code"], *code, "{text}: {answer}");
        assert_eq!(answer["reliable"], true, "{text}: {answer}");
    }
}

#[test]
fn probabilities_add_up_and_fall_in_order() {
    let answer = ok("detectLanguage", &json!({"text": "Hej, tak", "limit": 5}));
    let shares: Vec<f64> = (answer["languages"].as_array().unwrap().iter())
        .map(|entry| entry["probability"].as_f64().unwrap())
        .collect();
    assert_eq!(shares.len(), 5);
    assert_eq!(codes(&json!({"text": "Hej, tak"})).len(), 3);
    assert!(shares.is_sorted_by(|a, b| a >= b), "{shares:?}");
    assert!(shares.iter().sum::<f64>() <= 1.005, "{shares:?}");
    assert_eq!(answer["reliable"], false);

    let all = detect("Hej, tak", None).languages;
    let total: f64 = all.iter().map(|(_, share)| share).sum();
    assert!((total - 1.0).abs() < 0.02, "{total}");
}

#[test]
fn only_the_allowed_languages_are_ranked() {
    let text = "Tak for hjælpen";
    for names in [
        json!(["en", "da"]),
        json!(["eng", "DAN"]),
        json!([" English", "da-DK"]),
    ] {
        let mut ranked = codes(&json!({"text": text, "languages": names}));
        assert_eq!(ranked.remove(0), "da");
        assert!(ranked.iter().all(|code| code == "en"), "{ranked:?}");
    }
    let one = ok(
        "detectLanguage",
        &json!({"text": text, "languages": ["fr"]}),
    );
    assert_eq!(one["languages"][0]["probability"], 1.0);
    // Aliases: Norwegian and Filipino by their usual codes.
    let ranked = codes(&json!({"text": text, "languages": ["no", "fil", "in"]}));
    assert_eq!(ranked[0], "nb");
    // None of them is written in this script.
    let none = ok(
        "detectLanguage",
        &json!({"text": "Доброе утро", "languages": ["en"]}),
    );
    assert_eq!(
        none,
        json!({"languages": [], "reliable": false, "script": "Cyrillic"})
    );
}

#[test]
fn han_characters_are_chinese_or_japanese() {
    let ranked = |text: &str| {
        let guess = detect(text, None);
        assert_eq!(guess.script.as_deref(), Some("Han"));
        guess.languages
    };
    assert_eq!(ranked("水"), [(Lang::Cmn, 0.95), (Lang::Jpn, 0.05)]);
    // Kana: a quarter of the characters, then 1 in 13, then 1 in 31.
    assert_eq!(ranked("東京都の"), [(Lang::Jpn, 0.95), (Lang::Cmn, 0.05)]);
    let few = format!("の{}", "東".repeat(12));
    assert_eq!(ranked(&few), [(Lang::Jpn, 0.6), (Lang::Cmn, 0.4)]);
    let fewer = format!("の{}", "東".repeat(30));
    assert_eq!(ranked(&fewer), [(Lang::Cmn, 0.6), (Lang::Jpn, 0.4)]);
    assert_eq!(
        codes(&json!({"text": "水", "languages": ["Japanese"]})),
        ["ja"]
    );
}

#[test]
fn addresses_and_handles_are_not_read() {
    for text in [
        "",
        " \n\t",
        "42 + 7 = 49!",
        "🎉🎉",
        "https://example.com/the/quick/brown/fox",
        "www.example.com someone@example.com @someone",
    ] {
        assert_eq!(detect(text, None), Guess::default(), "{text}");
    }
    let greek = detect("Δες https://example.com/a/long/english/address", None);
    assert_eq!(greek.languages, [(Lang::Ell, 1.0)]);
    // Written against the words, with no space between.
    let thai = detect("ดูที่https://example.com/a/long/english/address", None);
    assert_eq!(thai.languages, [(Lang::Tha, 1.0)]);
}

#[test]
fn only_the_start_of_a_long_text_is_read() {
    let mut text = "Good morning to you all. ".repeat(400);
    let start = detect(&text, None);
    text.push_str(&"Доброе утро всем вам. ".repeat(4000));
    assert_eq!(detect(&text, None), start);
}

/// Letters of many scripts, ones whose case changes their length, marks,
/// controls and signs.
const ODD: &str = "aZßİıſKåйЁљіґءپहנײ水のカ한ÿ\u{301}\u{0}\u{FFFD}'- @";

/// Every probability for `text` is one.
fn sound(text: &str) {
    for (_, share) in detect(text, None).languages {
        assert!(share > 0.0 && share <= 1.0, "{text:?}: {share}");
    }
}

#[test]
fn odd_texts_do_not_break_it() {
    for a in ODD.chars() {
        for b in ODD.chars() {
            sound(&String::from_iter([a, b]));
        }
    }
}

#[test]
#[ignore = "27,000 texts: run it in release after changing src/detect.rs or its crates"]
fn odd_texts_of_three_do_not_break_it() {
    for a in ODD.chars() {
        for b in ODD.chars() {
            for c in ODD.chars() {
                sound(&String::from_iter([a, b, c]));
            }
        }
    }
}

#[test]
fn every_language_reads_back_from_its_codes_and_name() {
    let skill = include_str!("../skills/language-detection/SKILL.md");
    let mut seen = std::collections::HashSet::new();
    for lang in Lang::all() {
        let (code, name) = code_and_name(*lang);
        assert!(seen.insert(code), "{code} is given once");
        let names = [code, lang.code(), name].map(str::to_owned);
        let parsed = parse_all(Some(&names)).unwrap();
        assert_eq!(parsed, Some(vec![*lang; 3]), "{name}");
        assert!(skill.contains(&format!("{name} `{code}`")), "{name}");
    }
}

#[test]
fn a_batch_answers_each_text_and_counts_them() {
    let texts: Vec<&str> = SENTENCES.iter().map(|(_, text)| *text).collect();
    let answer = ok("detectBatch", &json!({ "texts": texts }));
    for (index, (code, _)) in SENTENCES.iter().enumerate() {
        let result = &answer["results"][index];
        assert_eq!(result["index"], index);
        assert_eq!(result["languages"].as_array().unwrap().len(), 1);
        assert_eq!(result["languages"][0]["code"], *code);
    }
    let counted: Vec<&str> = (answer["counts"].as_array().unwrap().iter())
        .map(|entry| entry["code"].as_str().unwrap())
        .collect();
    assert_eq!(counted.len(), SENTENCES.len());
    assert!(counted.is_sorted(), "equal counts by code: {counted:?}");
    assert_eq!(
        (&answer["unreliable"], &answer["undetected"]),
        (&json!(0), &json!(0))
    );
}

#[test]
fn bad_input_is_refused() {
    let many = vec!["a"; MAX_TEXTS + 1];
    let cases = [
        ("detectLanguage", json!({}), "missing field `text`"),
        ("detectLanguage", json!({"text": "a", "bogus": 1}), "bogus"),
        (
            "detectLanguage",
            json!({"text": "a", "limit": 0}),
            "limit is 0: use 1 to 5",
        ),
        (
            "detectLanguage",
            json!({"text": "a", "languages": []}),
            "languages is empty",
        ),
        (
            "detectLanguage",
            json!({"text": "a", "languages": ["en", "tlh", "xx"]}),
            "xx",
        ),
        (
            "detectLanguage",
            json!({"text": "a", "languages": ["tlh"]}),
            "the languages are af, ak, am",
        ),
        ("detectBatch", json!({}), "missing field `texts`"),
        (
            "detectBatch",
            json!({"texts": ["a"], "limit": 6}),
            "limit is 6",
        ),
        (
            "detectBatch",
            json!({"texts": ["a"], "languages": [""]}),
            "not known",
        ),
        (
            "detectBatch",
            json!({"texts": []}),
            "texts has 0 texts: give 1 to 500",
        ),
        ("detectBatch", json!({"texts": many}), "texts has 501 texts"),
    ];
    for (tool, body, part) in cases {
        refused(tool, &body, part);
    }
}

#[test]
fn an_unknown_tool_is_not_found() {
    let error = call("translate", &json!({})).expect_err("no such tool");
    assert!(matches!(error, ConnectorError::NotFound(_)), "{error:?}");
}

#[test]
fn the_skill_ships_with_the_libraries_notices() {
    let shipped = format!("{:?}", LanguageDetector::skills());
    assert!(shipped.contains("language-detection/SKILL.md"));
    assert!(shipped.contains("language-detection/references/licenses.md"));
    let notices = include_str!("../skills/language-detection/references/licenses.md");
    for holder in ["Sergey Potapov", "Titus Wormer", "Quickwit Inc."] {
        assert!(notices.contains(holder), "{holder}");
    }
}

// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The messages the connector builds.

use crate::ConnectorError;
use crate::mime::{
    Address, File, MAX_MESSAGE_BYTES, Mail, address, addresses, boundary, build, file,
    header_addresses, header_text, mime_of,
};

fn invalid(result: Result<impl std::fmt::Debug, ConnectorError>) -> String {
    match result {
        Err(ConnectorError::InvalidInput(message)) => message,
        other => panic!("expected invalid input, got {other:?}"),
    }
}

fn to(text: &str) -> Address {
    address("to", text).unwrap()
}

#[test]
fn addresses_keep_or_encode_their_names() {
    assert_eq!(
        to(" ana@example.com "),
        Address {
            email: "ana@example.com".into(),
            header: "ana@example.com".into()
        }
    );
    assert_eq!(
        to("Ana Ruiz <ana@example.com>").header,
        "Ana Ruiz <ana@example.com>"
    );
    assert_eq!(to("<ana@example.com>").header, "ana@example.com");
    assert_eq!(
        to("\"Ruiz, Ana\" <ana@example.com>").header,
        "\"Ruiz, Ana\" <ana@example.com>"
    );
    assert_eq!(
        to(r#""Ana \"AR\" Ruiz" <ana@example.com>"#).header,
        r#""Ana \"AR\" Ruiz" <ana@example.com>"#
    );
    assert_eq!(
        to("Ana (Sales) <ana@example.com>").header,
        "\"Ana (Sales)\" <ana@example.com>"
    );
    assert_eq!(
        to("Back\\slash <b@example.com>").header,
        "\"Back\\\\slash\" <b@example.com>"
    );
    assert_eq!(
        to("Zoë Bühler <zoe@example.com>").header,
        "=?UTF-8?B?Wm/DqyBCw7xobGVy?= <zoe@example.com>"
    );
}

#[test]
fn bad_addresses_are_refused() {
    for bad in [
        "",
        "ana",
        "@example.com",
        "ana@",
        "a@b@c",
        "ana @example.com",
        "Ana <ana>",
        "zoë@example.com",
        "a,b@example.com",
    ] {
        let message = invalid(address("to[0]", bad));
        assert!(message.starts_with("to[0] \""), "{bad}: {message}");
        assert!(message.contains("is not an email address"), "{message}");
    }
    assert_eq!(
        invalid(address("cc[1]", "Ana\r\nBcc: x@y.z <ana@example.com>")),
        "cc[1] cannot hold line breaks or control characters"
    );
    assert_eq!(
        invalid(addresses("to", &["a@b.co".into(), "nope".into()])),
        "to[1] \"nope\" is not an email address: give name@example.com or Name <name@example.com>"
    );
    assert_eq!(addresses("to", &[]).unwrap(), vec![]);
}

#[test]
fn header_addresses_split_outside_quotes_and_skip_groups() {
    let found = header_addresses(
        "\"Ruiz, Ana\" <ana@example.com>, bo@example.com,, undisclosed-recipients:;, Cy <cy@example.com>",
    );
    let emails: Vec<&str> = found.iter().map(|a| a.email.as_str()).collect();
    assert_eq!(
        emails,
        ["ana@example.com", "bo@example.com", "cy@example.com"]
    );
    assert_eq!(found[0].header, "\"Ruiz, Ana\" <ana@example.com>");
    assert_eq!(
        header_addresses("Odd <odd,one@example.com>, Dee\r\n <dee@example.com>")
            .iter()
            .map(|a| a.header.clone())
            .collect::<Vec<_>>(),
        ["Dee <dee@example.com>"]
    );
    assert_eq!(header_addresses(""), vec![]);
}

#[test]
fn header_text_is_one_line() {
    assert!(header_text("subject", "Q3\treport — ünïcode").is_ok());
    assert_eq!(
        invalid(header_text("subject", "a\nBcc: x@y.z")),
        "subject must be one line, without line breaks or control characters"
    );
}

#[test]
fn files_are_checked_and_typed() {
    let pdf = file("attachment", " r.pdf ", None, vec![1]).unwrap();
    assert_eq!(
        pdf,
        File {
            filename: "r.pdf".into(),
            mime_type: "application/pdf".into(),
            bytes: vec![1]
        }
    );
    assert_eq!(
        file("attachment", "x", Some(" Text/CSV "), vec![])
            .unwrap()
            .mime_type,
        "text/csv"
    );
    for bad in ["", "  ", "a\nb"] {
        assert_eq!(
            invalid(file("attachments[2]", bad, None, vec![])),
            "attachments[2].filename must be one line of 1 to 255 bytes"
        );
    }
    assert!(invalid(file("a", &"x".repeat(256), None, vec![])).contains("1 to 255 bytes"));
    for bad in [
        "pdf",
        "/pdf",
        "application/",
        "text/plain; charset=x",
        "a b/c",
    ] {
        assert_eq!(
            invalid(file("attachment", "r.pdf", Some(bad), vec![])),
            format!("attachment.mimeType \"{bad}\" is not a media type such as application/pdf")
        );
    }
}

#[test]
fn media_types_come_from_extensions() {
    for (name, mime) in [
        ("a.PDF", "application/pdf"),
        ("a.txt", "text/plain"),
        ("a.md", "text/markdown"),
        ("a.csv", "text/csv"),
        ("a.htm", "text/html"),
        ("a.ics", "text/calendar"),
        ("a.json", "application/json"),
        ("a.xml", "application/xml"),
        ("a.png", "image/png"),
        ("a.jpeg", "image/jpeg"),
        ("a.gif", "image/gif"),
        ("a.webp", "image/webp"),
        ("a.svg", "image/svg+xml"),
        ("a.zip", "application/zip"),
        (
            "a.xlsx",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
        (
            "a.docx",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        ),
        (
            "a.pptx",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        ),
        ("noext", "application/octet-stream"),
        ("a.bin", "application/octet-stream"),
    ] {
        assert_eq!(mime_of(name), mime, "{name}");
    }
}

#[test]
fn a_plain_message_is_seven_bit_with_crlf() {
    let raw = build(&Mail {
        to: vec![to("Ana <ana@example.com>"), to("bo@example.com")],
        cc: vec![to("cy@example.com")],
        bcc: vec![to("dee@example.com")],
        subject: "Lunch?".into(),
        text: "Hi Ana,\nLunch?\r\nBo\r".into(),
        ..Mail::default()
    })
    .unwrap();
    assert_eq!(
        raw,
        "To: Ana <ana@example.com>,\r\n bo@example.com\r\n\
         Cc: cy@example.com\r\n\
         Bcc: dee@example.com\r\n\
         Subject: Lunch?\r\n\
         MIME-Version: 1.0\r\n\
         Content-Type: text/plain; charset=\"UTF-8\"\r\n\
         Content-Transfer-Encoding: 7bit\r\n\r\n\
         Hi Ana,\r\nLunch?\r\nBo\r\n\r\n"
    );
}

#[test]
fn unicode_and_long_lines_go_as_base64_and_encoded_words() {
    let subject = "Rapport trimestriel — Q3 résultats et prévisions pour l'année";
    let raw = build(&Mail {
        to: vec![to("a@b.co")],
        subject: subject.into(),
        text: "Grüße\n".into(),
        in_reply_to: Some("<a1@x>".into()),
        references: Some("<a0@x>  <a1@x>".into()),
        ..Mail::default()
    })
    .unwrap();
    assert!(raw.is_ascii());
    assert!(raw.contains("In-Reply-To: <a1@x>\r\nReferences: <a0@x>\r\n <a1@x>\r\n"));
    let subject_line = raw
        .split("Subject: ")
        .nth(1)
        .unwrap()
        .split("\r\nIn-Reply-To")
        .next()
        .unwrap();
    let words: Vec<&str> = subject_line.split("\r\n ").collect();
    assert_eq!(words.len(), 2, "{subject_line}");
    let decoded: String = words
        .iter()
        .map(|word| {
            assert!(word.len() <= 75, "{word}");
            let data = word
                .strip_prefix("=?UTF-8?B?")
                .and_then(|w| w.strip_suffix("?="))
                .unwrap();
            String::from_utf8(
                base64::Engine::decode(&base64::engine::general_purpose::STANDARD, data).unwrap(),
            )
            .unwrap()
        })
        .collect();
    assert_eq!(decoded, subject);
    assert!(raw.ends_with("Content-Transfer-Encoding: base64\r\n\r\nR3LDvMOfZQ0K\r\n"));

    for (subject, encoded) in [
        ("=?x?= looks encoded", true),
        (&"a".repeat(901), true),
        (&"a".repeat(900), false),
    ] {
        let raw = build(&Mail {
            subject: subject.to_owned(),
            ..Mail::default()
        })
        .unwrap();
        assert_eq!(raw.contains("Subject: =?UTF-8?B?"), encoded, "{subject}");
    }

    for text in ["x".repeat(999), "nul\0".into()] {
        let raw = build(&Mail {
            text,
            ..Mail::default()
        })
        .unwrap();
        assert!(raw.contains("Content-Transfer-Encoding: base64"));
    }
    let raw = build(&Mail {
        text: "x".repeat(998),
        ..Mail::default()
    })
    .unwrap();
    assert!(raw.contains("Content-Transfer-Encoding: 7bit"));
}

#[test]
fn html_and_files_nest_in_multiparts() {
    let raw = build(&Mail {
        to: vec![to("a@b.co")],
        subject: "Report".into(),
        text: "See attached.".into(),
        html: Some("<p>See attached.</p>".into()),
        files: vec![
            File {
                filename: "r\"1\".csv".into(),
                mime_type: "text/csv".into(),
                bytes: b"a,b\n".to_vec(),
            },
            File {
                filename: "café menü.pdf".into(),
                mime_type: "application/pdf".into(),
                bytes: vec![0; 60],
            },
        ],
        ..Mail::default()
    })
    .unwrap();
    let expected = "To: a@b.co\r\nSubject: Report\r\nMIME-Version: 1.0\r\n\
        Content-Type: multipart/mixed; boundary=\"mesher-mixed-0\"\r\n\r\n\
        --mesher-mixed-0\r\n\
        Content-Type: multipart/alternative; boundary=\"mesher-alternative-0\"\r\n\r\n\
        --mesher-alternative-0\r\n\
        Content-Type: text/plain; charset=\"UTF-8\"\r\nContent-Transfer-Encoding: 7bit\r\n\r\n\
        See attached.\r\n\
        --mesher-alternative-0\r\n\
        Content-Type: text/html; charset=\"UTF-8\"\r\nContent-Transfer-Encoding: 7bit\r\n\r\n\
        <p>See attached.</p>\r\n\
        --mesher-alternative-0--\r\n\
        --mesher-mixed-0\r\n\
        Content-Type: text/csv; name=\"r\\\"1\\\".csv\"\r\n\
        Content-Disposition: attachment; filename=\"r\\\"1\\\".csv\"\r\n\
        Content-Transfer-Encoding: base64\r\n\r\n\
        YSxiCg==\r\n\
        --mesher-mixed-0\r\n\
        Content-Type: application/pdf; name*=UTF-8''caf%C3%A9%20men%C3%BC.pdf\r\n\
        Content-Disposition: attachment; filename*=UTF-8''caf%C3%A9%20men%C3%BC.pdf\r\n\
        Content-Transfer-Encoding: base64\r\n\r\n";
    assert!(raw.starts_with(expected), "{raw}");
    let tail = &raw[expected.len()..];
    let lines: Vec<&str> = tail.split("\r\n").collect();
    assert_eq!(lines[0].len(), 76);
    assert_eq!(lines[1], "AAAA");
    assert_eq!(lines[2], "--mesher-mixed-0--");
}

#[test]
fn boundaries_avoid_the_content() {
    assert_eq!(boundary("mixed", &["a", "b"]), "mesher-mixed-0");
    assert_eq!(
        boundary("mixed", &["--mesher-mixed-0", "mesher-mixed-1"]),
        "mesher-mixed-2"
    );
}

#[test]
fn messages_over_35_mb_are_refused() {
    let big = build(&Mail {
        files: vec![File {
            filename: "big.bin".into(),
            mime_type: "application/octet-stream".into(),
            bytes: vec![0; MAX_MESSAGE_BYTES / 4 * 3],
        }],
        ..Mail::default()
    });
    let message = invalid(big);
    assert!(
        message.starts_with("the message is ")
            && message.contains("Gmail takes at most 36700160 (35 MB)"),
        "{message}"
    );
}

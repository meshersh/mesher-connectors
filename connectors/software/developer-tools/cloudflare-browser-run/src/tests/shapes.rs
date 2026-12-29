// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The answers the examples do not show: refusals and what to do about
//! them, cut texts, files from scripts, and browsers left open or not.

use super::*;

const DENIED: &str =
    r#"{"success":false,"errors":[{"code":10000,"message":"Authentication error"}]}"#;
const BAD_TOKEN: &str =
    r#"{"success":false,"errors":[{"code":1000,"message":"Invalid API Token"}]}"#;

fn opened() -> Value {
    json!({ "sessionId": SESSION, "targets": [{ "id": "W1", "type": "worker" }, { "id": TAB, "type": "page" }] })
}

/// What listing browsers says when it is refused with 401, `checks` being
/// the answers of the token checks.
fn denied(checks: Vec<Result<Response, HttpError>>) -> (String, Vec<String>) {
    let mut answers = vec![Ok(response(401, DENIED))];
    answers.extend(checks);
    let mut transport = FakeTransport::new(answers);
    let text = error_of(call("listBrowsers", &json!({}), &mut transport));
    let urls = transport.sent[1..].iter().map(|sent| sent.url.clone());
    (text, urls.collect())
}

#[test]
fn a_401_says_whether_the_token_or_its_permission_is_wrong() {
    let start = "Cloudflare answered 401: Authentication error (10000). The API token";
    let active = r#"{"success":true,"result":{"status":"active"}}"#;
    let (text, urls) = denied(vec![Ok(response(200, active))]);
    let works = format!("{start} itself works, but not for Browser Run on account {ACCOUNT}: give");
    assert!(text.starts_with(&works), "{text}");
    assert_eq!(urls, [format!("{DEFAULT_BASE_URL}/user/tokens/verify")]);

    // An account's token is unknown to the check for a user's.
    let (text, urls) = denied(vec![
        Ok(response(401, BAD_TOKEN)),
        Ok(response(200, active)),
    ]);
    assert!(text.starts_with(&works), "{text}");
    let own = format!("{DEFAULT_BASE_URL}/accounts/{ACCOUNT}/tokens/verify");
    assert_eq!(urls[1], own);

    let expired = r#"{"result":{"status":"expired"}}"#;
    let (text, _) = denied(vec![Ok(response(200, expired))]);
    assert!(
        text.starts_with(&format!("{start}'s status is expired: make")),
        "{text}"
    );
    let (text, _) = denied(vec![Ok(response(200, "<html>"))]);
    assert!(text.contains("status is unknown"), "{text}");

    let (text, _) = denied(vec![
        Ok(response(401, BAD_TOKEN)),
        Ok(response(401, BAD_TOKEN)),
    ]);
    let said = "(its token check: Cloudflare answered 401: Invalid API Token (1000)): make one";
    assert!(
        text.starts_with(&format!("{start} was refused {said}")),
        "{text}"
    );
    let lost = || Err(HttpError::Transport("reset".into()));
    let (text, _) = denied(vec![lost(), lost()]);
    assert!(
        text.starts_with(&format!("{start} was refused: make one")),
        "{text}"
    );
}

#[test]
fn a_refusal_says_what_to_do_about_it() {
    let script = json!({ "code": "x", "sessionId": SESSION });
    let page = json!({ "url": "https://a.com/" });
    let recording = json!({ "sessionId": SESSION });
    let cases = [
        ("readPage", &page, 422, "raise timeoutSeconds (at most 28)"),
        ("runBrowserScript", &script, 408, "several shorter scripts"),
        (
            "runBrowserScript",
            &script,
            410,
            "closed after its idle time",
        ),
        (
            "runBrowserScript",
            &script,
            404,
            "closed after its idle time",
        ),
        ("getRecording", &recording, 404, "recording: true"),
        (
            "readPage",
            &page,
            429,
            ". The account reached a Browser Run limit",
        ),
    ];
    for (tool, body, status, part) in cases {
        let mut transport = FakeTransport::new([Ok(response(status, REFUSAL))]);
        let text = error_of(call(tool, body, &mut transport));
        assert!(text.contains(part), "{tool} {status}: {text}");
    }
    let mut limited = response(429, "");
    limited.headers.push(("retry-after".into(), "7".into()));
    let mut transport = FakeTransport::new([Ok(limited)]);
    let text = error_of(call("readPage", &page, &mut transport));
    assert!(
        text.starts_with("Cloudflare answered 429. Retry after 7 s. The"),
        "{text}"
    );
}

#[test]
fn a_script_that_throws_says_where_and_what_it_logged() {
    let thrown = json!({
        "success": false,
        "errors": [
            { "code": 2000, "message": "foo is not defined", "detail": "Script location: line 3, column 15" },
            { "code": 1 },
        ],
        "meta": { "console": [
            { "level": "log", "args": ["at", { "n": 1 }] },
            { "args": ["b".repeat(600)] },
        ] },
    });
    let said = "Cloudflare answered 422: foo is not defined (2000), Script location: line 3, \
                column 15. Its console: log: at {\"n\":1} | log: bbb";
    // A new browser is closed.
    let closing = json!({ "status": "closing" });
    let answers = [(200, opened()), (422, thrown.clone()), (200, closing)];
    let mut transport = answering(&answers);
    let text = error_of(call(
        "runBrowserScript",
        &json!({ "code": "x" }),
        &mut transport,
    ));
    assert!(text.starts_with(said) && text.ends_with("b…"), "{text}");
    let first = "POST /devtools/browser?keep_alive=60000&targets=true";
    assert_eq!(line_of(&transport, 0), first);
    let last = format!("DELETE /devtools/browser/{SESSION}");
    assert_eq!(line_of(&transport, 2), last);

    // One to be kept is named instead.
    let mut transport = answering(&answers[..2]);
    let input = json!({ "code": "x", "keepOpen": true });
    let text = error_of(call("runBrowserScript", &input, &mut transport));
    let open = format!(". The browser is still open: sessionId {SESSION}, targetId {TAB}");
    assert!(text.ends_with(&open), "{text}");
    let mut targetless = opened();
    targetless["targets"] = json!([]);
    let mut transport = answering(&[(200, targetless), answers[1].clone()]);
    let text = error_of(call("runBrowserScript", &input, &mut transport));
    assert!(text.ends_with(&format!("sessionId {SESSION}")), "{text}");

    // One the caller named may be what is gone: nothing says it is open.
    let gone: Value = serde_json::from_str(REFUSAL).unwrap();
    let mut transport = answering(&[(410, gone)]);
    let input = json!({ "code": "x", "sessionId": SESSION });
    let text = error_of(call("runBrowserScript", &input, &mut transport));
    assert!(!text.contains("still open"), "{text}");
    assert_eq!(transport.sent.len(), 1);
}

#[test]
fn what_a_script_returns_arrives_as_what_it_is() {
    let run = |mime: &str, body: &[u8], library: &str| {
        let mut transport = FakeTransport::new([Ok(binary(200, mime, body))]);
        let input = json!({ "code": "x", "sessionId": SESSION, "library": library });
        let answer = call("runBrowserScript", &input, &mut transport).unwrap();
        let sent = transport.body(0).get("library").cloned();
        (structured_of(&answer), blocks_of(&answer), sent)
    };
    let plain = "application/octet-stream";
    for (mime, body, kind) in [
        (plain, &b"\x89PNG"[..], "image/png"),
        (plain, b"\xff\xd8\xff", "image/jpeg"),
        (plain, b"RIFF....WEBP", "image/webp"),
        (plain, b"%PDF-1", "application/pdf"),
        (plain, b"zip", plain),
        ("application/zip", b"zip", "application/zip"),
    ] {
        let (answer, blocks, _) = run(mime, body, "puppeteer");
        let file = json!({ "mimeType": kind, "bytes": body.len() });
        assert_eq!(answer["file"], file);
        assert_eq!(blocks.len(), 1);
        assert_eq!(answer.get("result"), None);
    }
    let (answer, _, sent) = run("text/csv; charset=utf-8", b"a,b", "cdp");
    let open = json!({ "result": "a,b", "sessionId": SESSION, "open": true });
    assert_eq!((answer, sent), (open, None), "CDP is the API's own default");
}

#[test]
fn a_new_browser_takes_its_options_and_must_have_an_id() {
    let answer = json!({ "sessionId": SESSION });
    let done = json!({ "result": null });
    let closing = json!({ "status": "closing" });
    let mut transport = answering(&[(200, answer), (200, done), (200, closing)]);
    let input = json!({
        "code": "x", "recording": true, "keepAliveSeconds": 30, "allowedDomains": [],
        "blockedDomains": ["*.ads.com"],
    });
    let got = ok("runBrowserScript", &input, &mut transport);
    let expected = json!({ "result": null, "sessionId": SESSION, "open": false });
    assert_eq!(got, expected);
    let first = "POST /devtools/browser?keep_alive=30000&targets=true&recording=true";
    assert_eq!(line_of(&transport, 0), first);
    let rules = json!({ "guardrails": { "allowedDomains": [], "deniedDomains": ["*.ads.com"] } });
    assert_eq!(transport.body(0), rules);
    assert_eq!(transport.body(1).get("targetId"), None);

    for (tool, input) in [
        ("openBrowser", json!({})),
        ("crawlSite", json!({ "url": "https://a.com" })),
    ] {
        let got = call(tool, &input, &mut answering(&[(200, json!({}))]));
        let got = format!("{:?}", got.unwrap_err());
        assert!(got.contains("did not say the id"), "{tool}: {got}");
    }
}

#[test]
fn a_browser_opens_without_a_page_and_closes_when_its_link_fails() {
    let link = json!({ "id": TAB, "devtoolsFrontendUrl": "https://live.browser.run/ui/view" });
    let mut transport = answering(&[(200, opened()), (200, link)]);
    let input = json!({ "readOnly": true, "linkMinutes": 1 });
    let got = ok("openBrowser", &input, &mut transport);
    assert_eq!(got.get("url"), None);
    assert_eq!(got["targetId"], TAB);
    let view = json!({
        "mode": "tab", "expiresInMs": 60000, "targetId": TAB, "guardrails": { "mode": "readonly" },
    });
    assert_eq!(transport.body(1), view);

    let closing = json!({ "status": "closing" });
    let refusal: Value = serde_json::from_str(REFUSAL).unwrap();
    let mut transport = answering(&[(200, opened()), (500, refusal), (200, closing)]);
    let text = error_of(call("openBrowser", &json!({}), &mut transport));
    assert_eq!(text, REFUSED);
    let last = format!("DELETE /devtools/browser/{SESSION}");
    assert_eq!(line_of(&transport, 2), last);
}

#[test]
fn a_live_view_without_a_tab_leaves_the_choice_to_the_api() {
    for mode in ["full", "devtools"] {
        let mut transport = answering(&[(200, json!({ "id": TAB }))]);
        let input = json!({ "sessionId": SESSION, "mode": mode });
        ok("getLiveView", &input, &mut transport);
        let sent = json!({ "mode": mode, "expiresInMs": 600_000 });
        assert_eq!(transport.body(0), sent);
    }
}

#[test]
fn long_texts_are_cut_and_say_so() {
    let page = json!({ "result": { "markdown": "abcdef", "content": "abc" } });
    let input = json!({ "html": "<p>", "formats": ["markdown", "html"], "maxCharacters": 3 });
    let got = ok("readPage", &input, &mut answering(&[(200, page)]));
    let cut = json!({ "markdown": "abc…", "html": "abc", "truncated": ["markdown"] });
    assert_eq!(got, cut);

    let record = json!({ "url": "u", "status": "completed", "html": "abcd", "json": { "a": 1 } });
    let crawl = json!({ "result": { "records": [record], "cursor": "x" } });
    let input = json!({ "crawlId": CRAWL, "maxCharacters": 3 });
    let got = ok("getCrawl", &input, &mut answering(&[(200, crawl)]));
    let cut = json!({
        "url": "u", "status": "completed", "html": "abc…", "data": { "a": 1 }, "truncated": true,
    });
    assert_eq!((&got["pages"][0], &got["nextCursor"]), (&cut, &json!("x")));
}

#[test]
fn the_tree_alone_is_under_its_name_and_null_when_nothing_matches() {
    let page = json!({ "result": { "accessibilityTree": null } });
    let mut transport = answering(&[(200, page)]);
    let input = json!({ "html": "<p>", "formats": ["accessibilityTree"], "treeRoot": "#no" });
    let got = ok("readPage", &input, &mut transport);
    assert_eq!(got, json!({ "accessibilityTree": null }));
    assert_eq!(line_of(&transport, 0), "POST /accessibilityTree");
}

#[test]
fn a_crawl_is_waited_for_with_growing_pauses() {
    let running = json!({ "result": { "status": "running" } });
    let answers: Vec<_> = (0..6).map(|_| (200, running.clone())).collect();
    let mut transport = answering(&answers);
    let mut waits = Waits::default();
    let input = request("getCrawl", &json!({ "crawlId": CRAWL, "waitSeconds": 13 }));
    let got = finish(run(&input, &mut transport, &settings(), &mut waits)).unwrap();
    assert_eq!(structured_of(&got)["status"], "running");
    assert_eq!(waits.0, [1, 2, 2, 5, 3]);
}

#[test]
fn a_closed_browser_has_no_tabs_and_odd_times_are_left_out() {
    let closed = json!({ "sessionId": SESSION, "startTime": "?", "endTime": 1_500 });
    let mut transport = answering(&[(200, closed)]);
    let got = ok(
        "listBrowsers",
        &json!({ "sessionId": SESSION }),
        &mut transport,
    );
    let one = json!({
        "sessionId": SESSION, "open": false, "inUse": false, "endedAt": "1970-01-01T00:00:01Z",
    });
    assert_eq!(got, json!({ "browsers": [one] }));
    let mut transport = answering(&[(200, json!([]))]);
    ok("listBrowsers", &json!({ "offset": 5 }), &mut transport);
    assert_eq!(
        line_of(&transport, 0),
        "GET /devtools/session?limit=50&offset=5"
    );
}

#[test]
fn a_recording_without_requests_or_tabs_is_answered() {
    let tab = json!({ "type": 4, "data": { "href": "https://a.com/" } });
    let recording = json!({ "result": { "duration": 9, "events": { TAB: [tab, tab] } } });
    let mut transport = answering(&[(200, recording.clone())]);
    let got = ok(
        "getRecording",
        &json!({ "sessionId": SESSION }),
        &mut transport,
    );
    let tabs = json!([{ "targetId": TAB, "pages": ["https://a.com/"] }]);
    assert_eq!(
        got,
        json!({ "sessionId": SESSION, "durationMs": 9, "tabs": tabs })
    );

    let mut transport = answering(&[(200, json!({ "result": {} }))]);
    let input = json!({ "sessionId": SESSION, "requests": true });
    let got = ok("getRecording", &input, &mut transport);
    assert_eq!(got, json!({ "sessionId": SESSION, "tabs": [] }));

    let entry = |status: u16| json!({ "response": { "status": status } });
    let har = json!({ "log": { "entries": [entry(200), entry(0)] } });
    let mut transport = answering(&[(200, recording), (200, har)]);
    let input = json!({ "sessionId": SESSION, "requests": true, "targetId": "B2", "limit": 1 });
    let got = ok("getRecording", &input, &mut transport);
    assert_eq!(
        (&got["requestCount"], &got["requests"]),
        (&json!(2), &json!([{ "status": 200 }]))
    );
    let line = format!("GET /recording/{SESSION}/network?target=B2&format=har");
    assert_eq!(line_of(&transport, 1), line);
}

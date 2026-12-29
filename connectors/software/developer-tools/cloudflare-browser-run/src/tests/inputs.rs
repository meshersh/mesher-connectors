// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! What the tools refuse before anything is sent, and how each option
//! reaches the API.

use super::*;

/// `(tool, body, part of the refusal)`; `SID` and `CID` stand for a
/// session's and a crawl's id.
const CASES: &[(&str, &str, &str)] = &[
    ("readPage", "{}", "either url or html"),
    (
        "readPage",
        r#"{"url":"https://a.com","html":"<p>"}"#,
        "either url or html",
    ),
    (
        "readPage",
        r#"{"url":"file:///etc/passwd"}"#,
        "must start with https://",
    ),
    (
        "readPage",
        r#"{"url":"https://a.com","timeoutSeconds":29}"#,
        "timeoutSeconds is 29: give 1 to 28",
    ),
    (
        "readPage",
        r#"{"url":"https://a.com","timeoutSeconds":5,"delaySeconds":5}"#,
        "less than timeoutSeconds (5)",
    ),
    (
        "readPage",
        r#"{"url":"https://a.com","waitUntil":"idle"}"#,
        "unknown variant",
    ),
    (
        "readPage",
        r#"{"url":"https://a.com","formats":[]}"#,
        "at least one",
    ),
    (
        "readPage",
        r#"{"url":"https://a.com","formats":["screenshot"]}"#,
        "call takeScreenshot",
    ),
    ("takeScreenshot", "{}", "either url or html"),
    (
        "takeScreenshot",
        r#"{"url":"ftp://a.com"}"#,
        "must start with",
    ),
    (
        "takeScreenshot",
        r#"{"url":"https://a.com","quality":50}"#,
        "png has none",
    ),
    ("createPdf", "{}", "either url or html"),
    ("createPdf", r#"{"url":"ftp://a.com"}"#, "must start with"),
    ("extractData", r#"{"prompt":"x"}"#, "either url or html"),
    ("extractData", r#"{"url":"ftp://a.com"}"#, "must start with"),
    (
        "extractData",
        r#"{"url":"https://a.com"}"#,
        "a prompt, a schema or both",
    ),
    (
        "extractData",
        r#"{"url":"https://a.com","prompt":"x","model":"openai/gpt"}"#,
        "not one of Workers AI",
    ),
    ("crawlSite", "{}", "the url to start from"),
    ("crawlSite", r#"{"url":"a.com"}"#, "must start with"),
    (
        "crawlSite",
        r#"{"url":"https://a.com","userAgent":"x"}"#,
        "unknown field `userAgent`",
    ),
    (
        "crawlSite",
        r#"{"url":"https://a.com","waitSeconds":101}"#,
        "waitSeconds is 101",
    ),
    (
        "crawlSite",
        r#"{"url":"https://a.com","maxPages":0}"#,
        "maxPages is 0",
    ),
    (
        "crawlSite",
        r#"{"url":"https://a.com","formats":[]}"#,
        "formats is empty",
    ),
    (
        "crawlSite",
        r#"{"url":"https://a.com","formats":["data"]}"#,
        "a prompt, a schema or both",
    ),
    (
        "crawlSite",
        r#"{"url":"https://a.com","prompt":"x"}"#,
        "need data among the formats",
    ),
    (
        "crawlSite",
        r#"{"url":"https://a.com","schema":{}}"#,
        "need data among the formats",
    ),
    (
        "crawlSite",
        r#"{"url":"https://a.com","modifiedSince":"soon"}"#,
        "\"soon\" is not a date",
    ),
    (
        "crawlSite",
        r#"{"url":"https://a.com","render":false,"waitUntil":"load"}"#,
        "no browser runs",
    ),
    (
        "getCrawl",
        r#"{"crawlId":"12"}"#,
        "crawlId \"12\" is not an id",
    ),
    (
        "getCrawl",
        r#"{"crawlId":"CID","waitSeconds":101}"#,
        "waitSeconds is 101",
    ),
    (
        "getCrawl",
        r#"{"crawlId":"CID","limit":101}"#,
        "limit is 101",
    ),
    (
        "cancelCrawl",
        r#"{"crawlId":"zzzzzzzz-23e8-4394-bc31-27404bf4348f"}"#,
        "is not an id",
    ),
    ("runBrowserScript", r#"{"code":" "}"#, "code is empty"),
    (
        "runBrowserScript",
        r#"{"code":"x","timeoutSeconds":0}"#,
        "timeoutSeconds is 0",
    ),
    (
        "runBrowserScript",
        r#"{"code":"x","targetId":"A1"}"#,
        "targetId needs its sessionId",
    ),
    (
        "runBrowserScript",
        r#"{"code":"x","targetId":"../a","sessionId":"SID"}"#,
        "not a tab's id",
    ),
    (
        "runBrowserScript",
        r#"{"code":"x","sessionId":"../x"}"#,
        "is not an id",
    ),
    (
        "runBrowserScript",
        r#"{"code":"x","sessionId":"SID","recording":true}"#,
        "leave them out",
    ),
    (
        "runBrowserScript",
        r#"{"code":"x","sessionId":"SID","keepAliveSeconds":60}"#,
        "leave them out",
    ),
    (
        "runBrowserScript",
        r#"{"code":"x","sessionId":"SID","allowedDomains":[]}"#,
        "leave them out",
    ),
    (
        "runBrowserScript",
        r#"{"code":"x","sessionId":"SID","blockedDomains":["a.com"]}"#,
        "leave them out",
    ),
    (
        "runBrowserScript",
        r#"{"code":"x","keepAliveSeconds":5}"#,
        "keepAliveSeconds is 5",
    ),
    ("openBrowser", r#"{"url":"a.com"}"#, "must start with"),
    ("openBrowser", r#"{"linkMinutes":61}"#, "linkMinutes is 61"),
    (
        "openBrowser",
        r#"{"allowedDomains":["https://a.com"]}"#,
        "allowedDomains \"https://a.com\" is not a hostname",
    ),
    (
        "openBrowser",
        r#"{"blockedDomains":["*.*.com"]}"#,
        "blockedDomains \"*.*.com\" is not a hostname",
    ),
    (
        "openBrowser",
        r#"{"blockedDomains":[""]}"#,
        "is not a hostname",
    ),
    ("getLiveView", r#"{"sessionId":"x"}"#, "is not an id"),
    (
        "getLiveView",
        r#"{"sessionId":"SID","targetId":""}"#,
        "not a tab's id",
    ),
    (
        "getLiveView",
        r#"{"sessionId":"SID","linkMinutes":0}"#,
        "linkMinutes is 0",
    ),
    ("listBrowsers", r#"{"sessionId":"x"}"#, "is not an id"),
    ("listBrowsers", r#"{"limit":201}"#, "limit is 201"),
    (
        "closeBrowsers",
        r#"{"sessionIds":[]}"#,
        "the number of sessionIds is 0",
    ),
    (
        "closeBrowsers",
        r#"{"sessionIds":["SID","x"]}"#,
        "is not an id",
    ),
    ("getRecording", r#"{"sessionId":"x"}"#, "is not an id"),
    (
        "getRecording",
        r#"{"sessionId":"SID","targetId":"-"}"#,
        "not a tab's id",
    ),
    (
        "getRecording",
        r#"{"sessionId":"SID","requests":true,"limit":0}"#,
        "limit is 0",
    ),
    (
        "getRecording",
        r#"{"sessionId":"SID","targetId":"A1"}"#,
        "requests: true",
    ),
    (
        "getRecording",
        r#"{"sessionId":"SID","failedOnly":true}"#,
        "requests: true",
    ),
    (
        "getRecording",
        r#"{"sessionId":"SID","limit":5}"#,
        "requests: true",
    ),
];

#[test]
fn input_the_api_would_refuse_is_not_sent() {
    for (tool, body, part) in CASES {
        let body = body.replace("SID", SESSION).replace("CID", CRAWL);
        let message = refused(tool, &serde_json::from_str(&body).unwrap());
        assert!(message.contains(part), "{tool} {body}: {message}");
    }
    let many = vec!["a.com"; 51];
    let message = refused("openBrowser", &json!({ "allowedDomains": many }));
    assert_eq!(message, "allowedDomains takes at most 50 hostnames");
}

#[test]
fn the_account_is_an_id_or_an_address_that_holds_it() {
    let sent_to = |value: &str| {
        let settings = FakeSettings::new([("account_id", value), ("base_url", "https://gw.test/")]);
        let mut transport = answering(&[(200, json!([]))]);
        let answer = call_with("listBrowsers", &json!({}), &mut transport, &settings);
        answer.map(|_| transport.sent[0].url.clone())
    };
    let url = format!("https://gw.test/accounts/{ACCOUNT}/browser-run/devtools/session?limit=50");
    let upper = ACCOUNT.to_ascii_uppercase();
    for value in [
        ACCOUNT,
        &upper,
        &format!("https://dash.cloudflare.com/{ACCOUNT}/workers?x=1"),
        &format!("https://dash.cloudflare.com/{ACCOUNT}?x=1"),
    ] {
        assert_eq!(sent_to(value).unwrap(), url, "{value}");
    }
    let bad = format!("{:?}", sent_to("acme").unwrap_err());
    assert!(bad.contains("holds no Cloudflare account ID"), "{bad}");
    let mut transport = FakeTransport::default();
    let unset = FakeSettings::default();
    let unset = call_with("listBrowsers", &json!({}), &mut transport, &unset);
    let unset = format!("{:?}", unset.unwrap_err());
    assert!(unset.contains("account_id input is not set"), "{unset}");
}

#[test]
fn every_way_to_load_a_page_reaches_the_api() {
    let mut transport = answering(&[(200, json!({ "success": true, "result": "<p>" }))]);
    let answer = ok(
        "readPage",
        &json!({
            "url": "https://a.com/", "formats": ["html", "html"], "timeoutSeconds": 10,
            "bestEffort": true, "waitForSelector": "main", "delaySeconds": 2,
            "cookies": [
                { "name": "a", "value": "1" },
                { "name": "b", "value": "2", "domain": "a.com", "path": "/", "secure": true, "httpOnly": true },
                { "name": "c", "value": "3", "url": "https://b.com/" },
            ],
            "headers": { "X-Team": "qa" }, "basicAuth": { "username": "u", "password": "p" },
            "userAgent": "probe", "viewport": { "width": 800, "height": 600 },
            "blockResources": ["image", "font"], "javascript": false, "injectJs": "go()",
            "engine": "kitesurf", "cacheSeconds": 0, "visibleLinksOnly": true,
        }),
        &mut transport,
    );
    assert_eq!(answer, json!({ "url": "https://a.com/", "html": "<p>" }));
    assert_eq!(
        line_of(&transport, 0),
        "POST /content?cacheTTL=0&browser=kitesurf"
    );
    let expected = json!({
        "url": "https://a.com/", "actionTimeout": 10000,
        "waitForSelector": { "selector": "main", "timeout": 5000 },
        "bestAttempt": true, "gotoOptions": { "timeout": 5000 }, "waitForTimeout": 2000,
        "cookies": [
            { "name": "a", "value": "1", "url": "https://a.com/" },
            { "name": "b", "value": "2", "domain": "a.com", "path": "/", "secure": true, "httpOnly": true },
            { "name": "c", "value": "3", "url": "https://b.com/" },
        ],
        "setExtraHTTPHeaders": { "X-Team": "qa" },
        "authenticate": { "username": "u", "password": "p" },
        "userAgent": "probe", "viewport": { "width": 800, "height": 600 },
        "rejectResourceTypes": ["image", "font"], "setJavaScriptEnabled": false,
        "addScriptTag": [{ "content": "go()" }], "visibleLinksOnly": true,
    });
    assert_eq!(transport.body(0), expected);
}

#[test]
fn every_option_of_the_files_reaches_the_api() {
    let mut transport = FakeTransport::new([Ok(binary(200, "image/webp; x=1", b"RIFF"))]);
    let input = json!({
        "html": "<p>", "format": "webp", "selector": "#a", "transparent": true,
        "scrollFirst": true, "engine": "chromium",
    });
    let answer = ok("takeScreenshot", &input, &mut transport);
    assert_eq!(answer, json!({ "mimeType": "image/webp", "bytes": 4 }));
    let sent = transport.body(0);
    let options = json!({ "type": "webp", "omitBackground": true });
    assert_eq!(sent["screenshotOptions"], options);
    assert_eq!(
        (&sent["selector"], &sent["scrollPage"]),
        (&json!("#a"), &json!(true))
    );

    let mut transport = FakeTransport::new([Ok(response(200, "%PDF"))]);
    let input = json!({
        "url": "https://a.com/", "landscape": true, "background": false, "scale": 0.5,
        "pageRanges": "1-2", "headerHtml": "<b>", "outline": true,
    });
    let answer = call("createPdf", &input, &mut transport).unwrap();
    assert_eq!(structured_of(&answer)["mimeType"], "application/pdf");
    let block = &blocks_of(&answer)[0]["resource"];
    assert_eq!(block["blob"], "JVBERg==");
    let options = json!({
        "landscape": true, "printBackground": false, "scale": 0.5, "pageRanges": "1-2",
        "displayHeaderFooter": true, "headerTemplate": "<b>", "footerTemplate": "<span></span>",
        "outline": true, "timeout": 25000,
    });
    assert_eq!(transport.body(0)["pdfOptions"], options);

    let mut transport = FakeTransport::new([Ok(response(200, "%PDF"))]);
    ok("createPdf", &json!({ "html": "<p>" }), &mut transport);
    let options = json!({ "printBackground": true, "timeout": 25000 });
    assert_eq!(transport.body(0)["pdfOptions"], options);
}

#[test]
fn a_model_and_a_schema_alone_reach_the_api() {
    let mut transport = answering(&[(200, json!({ "result": { "a": 1 }, "meta": {} }))]);
    let model = "workers-ai/@cf/meta/llama";
    let input = json!({ "html": "<p>", "schema": { "type": "object" }, "model": model });
    let answer = ok("extractData", &input, &mut transport);
    assert_eq!(answer, json!({ "data": { "a": 1 } }));
    let sent = transport.body(0);
    assert_eq!(sent["custom_ai"], json!([{ "model": model }]));
    assert_eq!(sent.get("prompt"), None);
}

#[test]
fn every_option_of_a_crawl_reaches_the_api() {
    let running = json!({ "result": { "status": "running", "records": [] } });
    let mut transport = answering(&[(200, json!({ "result": CRAWL })), (200, running)]);
    let input = json!({
        "url": "https://a.com/", "maxDepth": 3, "formats": ["html", "data"], "prompt": "names",
        "exclude": ["**/old/**"], "subdomains": true, "externalLinks": true, "source": "links",
        "maxAgeSeconds": 0, "purposes": ["search", "ai-train"], "contentUse": "full",
        "ownSite": true, "waitSeconds": 0, "engine": "kitesurf", "waitUntil": "load",
        "blockResources": ["media"],
    });
    let answer = ok("crawlSite", &input, &mut transport);
    assert_eq!(
        answer,
        json!({ "crawlId": CRAWL, "status": "running", "pages": [] })
    );
    let expected = json!({
        "gotoOptions": { "waitUntil": "load" }, "rejectResourceTypes": ["media"],
        "browser": "kitesurf", "url": "https://a.com/", "limit": 10, "depth": 3,
        "formats": ["html", "json"], "jsonOptions": { "prompt": "names" },
        "options": {
            "excludePatterns": ["**/old/**"], "includeSubdomains": true,
            "includeExternalLinks": true,
        },
        "source": "links", "maxAge": 0, "crawlPurposes": ["search", "ai-train"],
        "contentUse": "full", "ownedZoneCrawl": true,
    });
    assert_eq!(transport.body(0), expected);
}

#[test]
fn every_state_filters_a_crawl() {
    for state in [
        "queued",
        "completed",
        "disallowed",
        "skipped",
        "errored",
        "cancelled",
    ] {
        let mut transport = answering(&[(200, json!({ "result": {} }))]);
        let input = json!({ "crawlId": CRAWL, "pageStatus": state });
        ok("getCrawl", &input, &mut transport);
        let line = format!("GET /crawl/{CRAWL}?limit=10&status={state}&cacheTTL=0");
        assert_eq!(line_of(&transport, 0), line);
    }
}

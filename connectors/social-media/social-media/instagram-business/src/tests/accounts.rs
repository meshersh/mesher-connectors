// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use crate::tests::{ACCOUNT, ONE_ACCOUNT, answer_of, param, refuses, sent, tool_error_of};

const REFUSED: &str = r#"{"error":{"message":"(#100) Tried accessing nonexisting field (assigned_instagram_accounts) on node type (User)","code":100}}"#;

#[test]
fn list_accounts_reads_a_system_user_tokens_assigned_accounts() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"data":[{"id":"17841405822304914","username":"examplebakery","name":"Example Bakery","biography":"Sourdough, stollen and coffee. Berlin.","website":"https://examplebakery.test","followers_count":12840,"follows_count":311,"media_count":642,"profile_picture_url":"https://scontent.cdninstagram.com/v/t51/profile.jpg"}],"paging":{"cursors":{"before":"B","after":"A"}}}"#,
    )]);
    let answer = answer_of("listAccounts", &json!({}), &mut transport);
    assert_eq!(
        answer,
        json!({
            "source": "assigned",
            "count": 1,
            "accounts": [{
                "id": ACCOUNT,
                "username": "examplebakery",
                "name": "Example Bakery",
                "biography": "Sourdough, stollen and coffee. Berlin.",
                "website": "https://examplebakery.test",
                "followers": 12840,
                "follows": 311,
                "mediaCount": 642,
                "profilePictureUrl": "https://scontent.cdninstagram.com/v/t51/profile.jpg"
            }]
        })
    );
    assert_eq!(
        sent(&transport, 0),
        "Get https://graph.facebook.com/v27.0/me/assigned_instagram_accounts"
    );
    assert_eq!(
        param(&transport, 0, "fields").as_deref(),
        Some(
            "id,username,name,biography,website,followers_count,follows_count,media_count,profile_picture_url"
        )
    );
    assert_eq!(param(&transport, 0, "limit").as_deref(), Some("100"));
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
}

#[test]
fn list_accounts_falls_back_to_the_accounts_linked_to_your_pages() {
    let mut transport = FakeTransport::answering([
        (400, REFUSED),
        (
            200,
            r#"{"data":[{"id":"104729381234567","name":"Example Bakery","instagram_business_account":{"id":"17841405822304914","username":"examplebakery","followers_count":12840}},{"id":"104729381234999","name":"No Instagram"}]}"#,
        ),
    ]);
    let answer = answer_of("listAccounts", &json!({}), &mut transport);
    assert_eq!(
        answer,
        json!({
            "source": "pages",
            "count": 1,
            "accounts": [{
                "id": ACCOUNT,
                "username": "examplebakery",
                "followers": 12840,
                "pageId": "104729381234567",
                "pageName": "Example Bakery"
            }]
        })
    );
    assert_eq!(
        sent(&transport, 1),
        "Get https://graph.facebook.com/v27.0/me/accounts"
    );
    assert!(
        param(&transport, 1, "fields")
            .unwrap()
            .starts_with("id,name,instagram_business_account{id,username,")
    );
}

#[test]
fn list_accounts_falls_back_to_a_page_tokens_own_account() {
    let mut transport = FakeTransport::answering([
        (400, REFUSED),
        (200, r#"{"data":[]}"#),
        (
            200,
            r#"{"id":"104729381234567","name":"Example Bakery","instagram_business_account":{"id":"17841405822304914"}}"#,
        ),
    ]);
    let answer = answer_of("listAccounts", &json!({}), &mut transport);
    assert_eq!(answer["source"], "page");
    assert_eq!(
        answer["accounts"],
        json!([{ "id": ACCOUNT, "pageId": "104729381234567", "pageName": "Example Bakery" }])
    );
    assert_eq!(
        sent(&transport, 2),
        "Get https://graph.facebook.com/v27.0/me"
    );
}

#[test]
fn list_accounts_says_what_to_check_when_it_finds_none() {
    let mut transport = FakeTransport::answering([
        (200, r#"{"data":[]}"#),
        (400, REFUSED),
        (200, r#"{"id":"1","name":"Pat"}"#),
    ]);
    let answer = answer_of("listAccounts", &json!({}), &mut transport);
    assert_eq!(answer["count"], 0);
    assert_eq!(answer.get("source"), None);
    assert!(
        answer["hint"]
            .as_str()
            .unwrap()
            .contains("link the account to a Facebook Page")
    );
}

#[test]
fn list_accounts_quotes_each_refusal_once_when_every_way_is_refused() {
    let other = r#"{"error":{"message":"(#200) Missing permission","code":200}}"#;
    let answer = tool_error_of(
        "listAccounts",
        &json!({}),
        &[(400, REFUSED), (403, other), (400, REFUSED)],
    );
    assert_eq!(
        answer,
        "Instagram answered 400: (#100) Tried accessing nonexisting field (assigned_instagram_accounts) on node type (User) (code 100) / Instagram answered 403: (#200) Missing permission (code 200)"
    );
}

#[test]
fn tools_act_as_the_only_account_or_ask_which() {
    let mut transport = FakeTransport::answering([(200, ONE_ACCOUNT), (200, r#"{"data":[]}"#)]);
    let answer = answer_of("listMedia", &json!({}), &mut transport);
    assert_eq!(answer["accountId"], ACCOUNT);
    assert_eq!(
        param(&transport, 0, "fields").as_deref(),
        Some("id,username")
    );

    let two = r#"{"data":[{"id":"17841405822304914","username":"examplebakery"},{"id":"17841400000000002"}]}"#;
    let answer = tool_error_of("listMedia", &json!({}), &[(200, two)]);
    assert_eq!(
        answer,
        "This token reaches several Instagram accounts: pass accountId, one of 17841405822304914 (@examplebakery), 17841400000000002"
    );

    let answer = tool_error_of(
        "listMedia",
        &json!({}),
        &[
            (200, r#"{"data":[]}"#),
            (200, r#"{"data":[]}"#),
            (400, REFUSED),
        ],
    );
    assert!(
        answer.starts_with("No Instagram professional account"),
        "{answer}"
    );

    refuses("listMedia", &json!({ "accountId": "me" }), "accountId");
}

#[test]
fn lookup_account_reads_another_business_accounts_profile_and_posts() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"business_discovery":{"id":"17841401441775531","username":"bluebottle","name":"Blue Bottle Coffee","biography":"Coffee roaster since 2002.","website":"https://bluebottlecoffee.com","followers_count":267788,"follows_count":140,"media_count":1205,"media":{"data":[{"id":"17858843269216389","caption":"New single origin from Huila","media_type":"VIDEO","media_product_type":"REELS","permalink":"https://www.instagram.com/reel/DSv0aBcDeFg/","timestamp":"2026-12-16T15:02:41+0000","like_count":5837,"comments_count":50,"view_count":77570}],"paging":{"cursors":{"before":"B","after":"QVFIUjRtc2VmTW"}}}},"id":"17841405822304914"}"#,
    )]);
    let answer = answer_of(
        "lookupAccount",
        &json!({ "accountId": ACCOUNT, "username": "@bluebottle", "limit": 1 }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "accountId": ACCOUNT,
            "account": {
                "id": "17841401441775531",
                "username": "bluebottle",
                "name": "Blue Bottle Coffee",
                "biography": "Coffee roaster since 2002.",
                "website": "https://bluebottlecoffee.com",
                "followers": 267788,
                "follows": 140,
                "mediaCount": 1205
            },
            "count": 1,
            "media": [{
                "id": "17858843269216389",
                "caption": "New single origin from Huila",
                "mediaType": "VIDEO",
                "productType": "REELS",
                "permalink": "https://www.instagram.com/reel/DSv0aBcDeFg/",
                "timestamp": "2026-12-16T15:02:41+0000",
                "likes": 5837,
                "comments": 50,
                "views": 77570
            }],
            "next": "QVFIUjRtc2VmTW"
        })
    );
    assert_eq!(
        sent(&transport, 0),
        "Get https://graph.facebook.com/v27.0/17841405822304914"
    );
    let fields = param(&transport, 0, "fields").unwrap();
    assert!(
        fields.starts_with("business_discovery.username(bluebottle){id,username,name,"),
        "{fields}"
    );
    assert!(fields.contains(",media.limit(1){id,caption,"), "{fields}");
}

#[test]
fn lookup_account_reads_on_from_a_cursor() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"business_discovery":{"id":"17841401441775531","media":{"data":[{"id":"1"}],"paging":{"cursors":{"after":"C"}}}}}"#,
    )]);
    let answer = answer_of(
        "lookupAccount",
        &json!({ "accountId": ACCOUNT, "username": "bluebottle", "after": "QVFIUjRt" }),
        &mut transport,
    );
    assert_eq!(answer["count"], 1);
    assert_eq!(answer.get("next"), None);
    assert!(
        param(&transport, 0, "fields")
            .unwrap()
            .contains(",media.after(QVFIUjRt).limit(12){")
    );
    refuses(
        "lookupAccount",
        &json!({ "username": "bluebottle", "limit": 101 }),
        "limit must be 1 to 100",
    );
}

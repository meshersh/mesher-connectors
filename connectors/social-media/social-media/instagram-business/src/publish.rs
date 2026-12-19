// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `publishPost`: an image, a carousel, a reel or a story, published in one
//! call. Instagram publishes in steps (the content publishing guide):
//! create a container per item from a public URL (`POST /{ig-id}/media`),
//! for a carousel one more that names them as `children`, wait until the
//! container's `status_code` is `FINISHED` (videos take a while), then
//! `POST /{ig-id}/media_publish` with its id. When processing outlasts the
//! wait, the answer names the containers so a later call can finish.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::accounts::account_id;
use crate::{Api, Created, Pause, call, ig_id, invalid, tool_error, username};

/// How long a call waits for processing unless it says, and at most.
const DEFAULT_WAIT: u64 = 120;
const MAX_WAIT: u64 = 240;

/// The longest caption and alternative text, and the most collaborators.
const MAX_CAPTION: usize = 2200;
const MAX_ALT_TEXT: usize = 1000;
const MAX_COLLABORATORS: usize = 3;

/// The most items of a carousel.
const MAX_CAROUSEL: usize = 20;

/// The longest media URL taken.
const MAX_URL: usize = 2048;

/// What to post.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    /// An image, or a carousel; one video goes out as a reel in the feed.
    #[default]
    Feed,
    /// One video.
    Reel,
    /// One image or video, for 24 hours.
    Story,
}

/// `publishPost`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PublishPost {
    account_id: Option<String>,
    kind: Option<Kind>,
    media: Option<Vec<Item>>,
    caption: Option<String>,
    location_id: Option<String>,
    collaborators: Option<Vec<String>>,
    share_to_feed: Option<bool>,
    cover_url: Option<String>,
    thumb_offset: Option<u64>,
    audio_name: Option<String>,
    is_ai_generated: Option<bool>,
    wait_seconds: Option<u64>,
    container_id: Option<String>,
    child_container_ids: Option<Vec<String>>,
}

/// One image or video.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Item {
    image_url: Option<String>,
    video_url: Option<String>,
    alt_text: Option<String>,
    user_tags: Option<Vec<UserTag>>,
}

/// A public account tagged on an item, with where on an image.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UserTag {
    username: String,
    x: Option<f64>,
    y: Option<f64>,
}

/// Form fields of a container.
type Form = Vec<(&'static str, String)>;

/// What to do, checked before anything is sent.
#[derive(Debug)]
enum Plan {
    /// Finish a container made earlier.
    Resume(String),
    /// Make one container.
    Single(Form),
    /// Make the items' containers (or take those made earlier), then the
    /// carousel's.
    Carousel { children: Vec<Child>, form: Form },
}

#[derive(Debug)]
enum Child {
    New(Form),
    Made(String),
}

/// How an item is posted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// A feed image.
    Image,
    /// A reel.
    Reel,
    /// A story.
    Story,
    /// An image or video in a carousel.
    CarouselItem,
}

/// `value` as a media URL: http or https, no spaces.
fn url(value: &str, field: &str) -> Result<String, Failure> {
    let value = value.trim();
    let ok = (value.starts_with("https://") || value.starts_with("http://"))
        && value.len() <= MAX_URL
        && !value.chars().any(char::is_whitespace);
    if ok {
        Ok(value.to_owned())
    } else {
        Err(invalid(format!(
            "{field} {value:?}: use a public http(s) URL Instagram can download"
        )))
    }
}

/// `user_tags` as Instagram takes it: a JSON list of usernames, with `x`
/// and `y` (0 to 1) where `role` places tags on the picture.
fn user_tags(tags: &[UserTag], role: Role, video: bool) -> Result<String, Failure> {
    let mut out = Vec::new();
    for tag in tags {
        let name = username(&tag.username, "userTags username")?;
        let place = match (tag.x, tag.y) {
            (Some(x), Some(y)) if (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) => {
                Some((x, y))
            }
            (None, None) => None,
            _ => return Err(invalid("userTags x and y go together, each from 0 to 1")),
        };
        let must_place = !video && matches!(role, Role::Image | Role::CarouselItem);
        match place {
            Some(_) if !must_place && role != Role::Story => {
                return Err(invalid(
                    "userTags x and y place tags on images and stories only",
                ));
            }
            None if must_place => {
                return Err(invalid("userTags on an image need x and y, from 0 to 1"));
            }
            Some((x, y)) => out.push(json!({ "username": name, "x": x, "y": y })),
            None => out.push(json!({ "username": name })),
        }
    }
    Ok(serde_json::Value::Array(out).to_string())
}

/// The form of one item's container in `role`.
fn item_form(item: &Item, role: Role) -> Result<Form, Failure> {
    let mut form = Form::new();
    let video = match (&item.image_url, &item.video_url) {
        (Some(image), None) if role != Role::Reel => {
            form.push(("image_url", url(image, "imageUrl")?));
            false
        }
        (None, Some(video)) => {
            form.push(("video_url", url(video, "videoUrl")?));
            true
        }
        (Some(_), None) => return Err(invalid("a reel is a video: give videoUrl")),
        _ => return Err(invalid("each media item takes an imageUrl or a videoUrl")),
    };
    match role {
        Role::Story => form.push(("media_type", "STORIES".into())),
        Role::Reel => form.push(("media_type", "REELS".into())),
        Role::CarouselItem => {
            if video {
                form.push(("media_type", "VIDEO".into()));
            }
            form.push(("is_carousel_item", "true".into()));
        }
        Role::Image => {}
    }
    if let Some(alt) = item.alt_text.as_deref() {
        if video || role == Role::Story {
            return Err(invalid("altText describes feed images only"));
        }
        if alt.chars().count() > MAX_ALT_TEXT {
            return Err(invalid(format!(
                "altText is too long: Instagram takes {MAX_ALT_TEXT} characters"
            )));
        }
        form.push(("alt_text", alt.to_owned()));
    }
    if let Some(tags) = item.user_tags.as_deref().filter(|tags| !tags.is_empty()) {
        form.push(("user_tags", user_tags(tags, role, video)?));
    }
    Ok(form)
}

impl PublishPost {
    /// Whether the call set an option of the published post.
    fn has_options(&self) -> bool {
        self.has_options_beyond_ai() || self.is_ai_generated.is_some()
    }

    fn has_reel_options(&self) -> bool {
        self.share_to_feed.is_some()
            || self.cover_url.is_some()
            || self.thumb_offset.is_some()
            || self.audio_name.is_some()
    }

    /// The fields the post itself carries (not its carousel items), for a
    /// post of `role`.
    fn post_fields(&self, role: Role, form: &mut Form) -> Result<(), Failure> {
        if role == Role::Story && self.has_options_beyond_ai() {
            return Err(invalid(
                "a story takes no caption, location, collaborators or reel options",
            ));
        }
        if role != Role::Reel && self.has_reel_options() {
            return Err(invalid(
                "shareToFeed, coverUrl, thumbOffset and audioName are for reels",
            ));
        }
        if let Some(caption) = self.caption.as_deref() {
            if caption.chars().count() > MAX_CAPTION {
                return Err(invalid(format!(
                    "caption is too long: Instagram takes {MAX_CAPTION} characters"
                )));
            }
            form.push(("caption", caption.to_owned()));
        }
        if let Some(location) = self.location_id.as_deref() {
            form.push(("location_id", ig_id(location, "locationId")?.to_owned()));
        }
        if let Some(collaborators) = &self.collaborators {
            if collaborators.len() > MAX_COLLABORATORS {
                return Err(invalid(format!(
                    "collaborators: at most {MAX_COLLABORATORS} usernames"
                )));
            }
            let names = collaborators
                .iter()
                .map(|name| username(name, "collaborators"))
                .collect::<Result<Vec<_>, _>>()?;
            form.push(("collaborators", json!(names).to_string()));
        }
        if role == Role::Reel {
            let share = self.share_to_feed.unwrap_or(true);
            form.push(("share_to_feed", share.to_string()));
            if let Some(cover) = self.cover_url.as_deref() {
                form.push(("cover_url", url(cover, "coverUrl")?));
            }
            if let Some(offset) = self.thumb_offset {
                form.push(("thumb_offset", offset.to_string()));
            }
            if let Some(audio) = self.audio_name.as_deref() {
                form.push(("audio_name", audio.trim().to_owned()));
            }
        }
        if let Some(ai) = self.is_ai_generated {
            form.push(("is_ai_generated", ai.to_string()));
        }
        Ok(())
    }

    fn has_options_beyond_ai(&self) -> bool {
        self.caption.is_some()
            || self.location_id.is_some()
            || self.collaborators.is_some()
            || self.has_reel_options()
    }

    /// What to do, checked.
    fn plan(&self, kind: Kind) -> Result<Plan, Failure> {
        if let Some(container) = self.container_id.as_deref() {
            if self.media.is_some() || self.child_container_ids.is_some() || self.has_options() {
                return Err(invalid(
                    "containerId finishes a container made earlier, with the options it was made with: pass it alone (with accountId and waitSeconds)",
                ));
            }
            return Ok(Plan::Resume(ig_id(container, "containerId")?.to_owned()));
        }
        if let Some(children) = &self.child_container_ids {
            if self.media.is_some() || kind != Kind::Feed {
                return Err(invalid(
                    "childContainerIds finishes a feed carousel: leave out media and kind",
                ));
            }
            if !(2..=MAX_CAROUSEL).contains(&children.len()) {
                return Err(invalid(format!(
                    "childContainerIds: a carousel has 2 to {MAX_CAROUSEL} items"
                )));
            }
            let children = children
                .iter()
                .map(|id| Ok(Child::Made(ig_id(id, "childContainerIds")?.to_owned())))
                .collect::<Result<Vec<_>, Failure>>()?;
            return self.carousel(children);
        }
        let items = match self.media.as_deref() {
            Some(items) if !items.is_empty() => items,
            _ => {
                return Err(invalid(
                    "publishPost needs media (or containerId to finish an earlier call)",
                ));
            }
        };
        match (kind, items) {
            (Kind::Feed, [item]) => {
                let role = if item.video_url.is_some() {
                    Role::Reel
                } else {
                    Role::Image
                };
                self.single(item, role)
            }
            (Kind::Feed, items) if items.len() <= MAX_CAROUSEL => {
                let children = items
                    .iter()
                    .map(|item| Ok(Child::New(item_form(item, Role::CarouselItem)?)))
                    .collect::<Result<Vec<_>, Failure>>()?;
                self.carousel(children)
            }
            (Kind::Feed, _) => Err(invalid(format!("a carousel has 2 to {MAX_CAROUSEL} items"))),
            (Kind::Reel, [item]) => self.single(item, Role::Reel),
            (Kind::Story, [item]) => self.single(item, Role::Story),
            (Kind::Reel | Kind::Story, _) => Err(invalid("a reel or a story has one media item")),
        }
    }

    fn single(&self, item: &Item, role: Role) -> Result<Plan, Failure> {
        let mut form = item_form(item, role)?;
        self.post_fields(role, &mut form)?;
        Ok(Plan::Single(form))
    }

    fn carousel(&self, children: Vec<Child>) -> Result<Plan, Failure> {
        let mut form: Form = vec![("media_type", "CAROUSEL".into())];
        self.post_fields(Role::CarouselItem, &mut form)?;
        Ok(Plan::Carousel { children, form })
    }
}

/// A container's processing status.
#[derive(Debug, Deserialize)]
struct Status {
    status_code: Option<String>,
    status: Option<String>,
}

/// What publishing answers.
#[derive(Debug, Deserialize)]
struct Published {
    id: String,
    config_issue: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Link {
    permalink: Option<String>,
}

/// Asks after containers, pausing while Instagram processes them, until
/// the call's time is spent.
struct Clock<'a, P: Pause> {
    pause: &'a mut P,
    left: u64,
    waited: u64,
    asked: u32,
}

impl<P: Pause> Clock<'_, P> {
    /// Whether container `id` is ready to publish: `false` when it was
    /// still processing as the time ran out.
    fn ready(
        &mut self,
        api: &Api,
        transport: &mut impl Transport,
        id: &str,
    ) -> Result<bool, Failure> {
        loop {
            let status: Status = call(
                transport,
                api.get(id, vec![("fields", Some("status_code,status".into()))]),
            )?;
            match status.status_code.as_deref() {
                Some("FINISHED") => return Ok(true),
                Some("IN_PROGRESS") => {}
                Some("PUBLISHED") => {
                    return Err(tool_error(format!(
                        "Container {id} is already published: find the post with listMedia"
                    )));
                }
                Some("EXPIRED") => {
                    return Err(tool_error(format!(
                        "Container {id} expired (containers last 24 hours): publish again from the media URLs"
                    )));
                }
                code => {
                    return Err(tool_error(format!(
                        "Instagram could not process container {id} ({}): {}",
                        code.unwrap_or("no status"),
                        status.status.as_deref().unwrap_or("no reason given")
                    )));
                }
            }
            if self.left == 0 {
                return Ok(false);
            }
            let step = match self.asked {
                0 => 3,
                1 => 5,
                _ => 10,
            }
            .min(self.left);
            self.asked += 1;
            self.pause.pause(step);
            self.left -= step;
            self.waited += step;
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    account_id: String,
    kind: Kind,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    media_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    permalink: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    container_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    child_container_ids: Option<Vec<String>>,
    waited_seconds: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    config_issue: Option<String>,
}

/// Creates a container on the account from `form`.
fn create(
    api: &Api,
    transport: &mut impl Transport,
    account_id: &str,
    form: &[(&str, String)],
) -> Result<String, Failure> {
    let created: Created = call(transport, api.post(&format!("{account_id}/media"), form))?;
    Ok(created.id)
}

/// Publishes an image, a carousel, a reel or a story, or finishes one an
/// earlier call left processing.
pub fn publish_post(
    api: &Api,
    transport: &mut impl Transport,
    pause: &mut impl Pause,
    input: &PublishPost,
) -> Result<ToolResponse, Failure> {
    let wait = input.wait_seconds.unwrap_or(DEFAULT_WAIT);
    if wait > MAX_WAIT {
        return Err(invalid(format!("waitSeconds must be 0 to {MAX_WAIT}")));
    }
    let kind = input.kind.unwrap_or_default();
    let plan = input.plan(kind)?;
    let account_id = account_id(api, transport, input.account_id.as_deref())?;
    let mut clock = Clock {
        pause,
        left: wait,
        waited: 0,
        asked: 0,
    };
    let mut answer = Answer {
        account_id,
        kind,
        status: "IN_PROGRESS",
        media_id: None,
        permalink: None,
        container_id: None,
        child_container_ids: None,
        waited_seconds: 0,
        config_issue: None,
    };
    let container = match plan {
        Plan::Resume(id) => id,
        Plan::Single(form) => create(api, transport, &answer.account_id, &form)?,
        Plan::Carousel { children, mut form } => {
            let mut ids = Vec::new();
            for child in children {
                ids.push(match child {
                    Child::New(form) => create(api, transport, &answer.account_id, &form)?,
                    Child::Made(id) => id,
                });
            }
            answer.child_container_ids = Some(ids.clone());
            for id in &ids {
                if !clock.ready(api, transport, id)? {
                    answer.waited_seconds = clock.waited;
                    return structured(&answer);
                }
            }
            form.push(("children", ids.join(",")));
            create(api, transport, &answer.account_id, &form)?
        }
    };
    answer.container_id = Some(container.clone());
    let ready = clock.ready(api, transport, &container)?;
    answer.waited_seconds = clock.waited;
    if !ready {
        return structured(&answer);
    }
    let published: Published = call(
        transport,
        api.post(
            &format!("{}/media_publish", answer.account_id),
            &[("creation_id", container)],
        ),
    )?;
    // The post is out: a permalink Graph fails to give is left out, not an
    // error.
    let link: Option<Link> = call(
        transport,
        api.get(&published.id, vec![("fields", Some("permalink".into()))]),
    )
    .ok();
    answer.status = "PUBLISHED";
    answer.permalink = link.and_then(|link| link.permalink);
    answer.media_id = Some(published.id);
    answer.config_issue = published.config_issue;
    structured(&answer)
}

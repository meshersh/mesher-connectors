// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `getGoals` and `manageGoals`.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::period::{Period, When};
use crate::value::{self, Kind, pick, pick_map};
use crate::{Client, Id, Params, api_error, invalid, params, upstream};

/// `getGoals`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct GoalsInput {
    site_id: Option<Id>,
    period: Option<Period>,
    date: Option<String>,
    segment: Option<String>,
}

/// The fields of a goal's definition: `(Matomo's name, ours, kind)`.
const GOAL_FIELDS: [(&str, &str, Kind); 10] = [
    ("idgoal", "goalId", Kind::Int),
    ("name", "name", Kind::Text),
    ("description", "description", Kind::Text),
    ("match_attribute", "matchAttribute", Kind::Text),
    ("pattern", "pattern", Kind::Text),
    ("pattern_type", "patternType", Kind::Text),
    ("case_sensitive", "caseSensitive", Kind::Flag),
    ("allow_multiple", "allowMultiple", Kind::Flag),
    ("revenue", "defaultRevenue", Kind::Float),
    (
        "event_value_as_revenue",
        "useEventValueAsRevenue",
        Kind::Flag,
    ),
];

/// A goal's figures in a period: `(Matomo's name, ours, kind)`.
const CONVERSION_FIELDS: [(&str, &str, Kind); 4] = [
    ("nb_conversions", "conversions", Kind::Int),
    ("nb_visits_converted", "convertedVisits", Kind::Int),
    ("conversion_rate", "conversionRate", Kind::Float),
    ("revenue", "revenue", Kind::Float),
];

/// The site's goals with their conversions, and its ecommerce orders and
/// abandoned carts.
pub(crate) fn get_goals(
    client: &mut Client<'_, impl Transport>,
    input: &GoalsInput,
) -> Result<ToolResponse, Failure> {
    let when = When::new(input.period, input.date.as_deref())?;
    when.single()?;
    let segment = input
        .segment
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let site = client.site(input.site_id.as_ref())?;
    let id = params([("idSite", site.to_string())]);
    let setup = client.bulk(&[
        ("SitesManager.getSiteFromId", id.clone()),
        ("Goals.getGoals", id.clone()),
    ])?;
    let shop = value::flag(&setup[0]["ecommerce"]);
    let goals = value::list(&setup[1]);
    let mut base = id;
    base.extend(when.params());
    if let Some(segment) = segment {
        base.push(("segment".to_owned(), segment.to_owned()));
    }
    base.push(("format_metrics".to_owned(), "0".to_owned()));
    let with_goal = |goal: String| {
        let mut query = base.clone();
        query.push(("idGoal".to_owned(), goal));
        query
    };
    let mut calls = vec![("Goals.get", base.clone())];
    for goal in &goals {
        calls.push(("Goals.get", with_goal(value::text(&goal["idgoal"]))));
    }
    if shop {
        calls.push(("Goals.get", with_goal("ecommerceOrder".to_owned())));
        calls.push(("Goals.get", with_goal("ecommerceAbandonedCart".to_owned())));
    }
    let figures = client.bulk(&calls)?;
    let listed = goals
        .iter()
        .zip(&figures[1..])
        .map(|(goal, figures)| {
            let mut out = pick_map(goal, &GOAL_FIELDS);
            out.extend(pick_map(figures, &CONVERSION_FIELDS));
            Value::Object(out)
        })
        .collect::<Vec<_>>();
    let ecommerce = if shop {
        let orders = &figures[goals.len() + 1];
        let carts = &figures[goals.len() + 2];
        let mut out = pick_map(
            orders,
            &[
                ("nb_conversions", "orders", Kind::Int),
                ("revenue", "revenue", Kind::Float),
                ("revenue_subtotal", "subtotal", Kind::Float),
                ("revenue_tax", "tax", Kind::Float),
                ("revenue_shipping", "shipping", Kind::Float),
                ("revenue_discount", "discount", Kind::Float),
                ("items", "items", Kind::Int),
                ("avg_order_revenue", "averageOrderValue", Kind::Float),
                ("conversion_rate", "conversionRate", Kind::Float),
            ],
        );
        out.extend(pick_map(
            carts,
            &[
                ("nb_conversions", "abandonedCarts", Kind::Int),
                ("revenue", "abandonedCartsRevenue", Kind::Float),
                ("items", "abandonedCartsItems", Kind::Int),
            ],
        ));
        Value::Object(out)
    } else {
        Value::Null
    };
    let mut out = json!({
        "siteId": site,
        "period": when.period.as_str(),
        "date": when.date,
        "currency": value::text(&setup[0]["currency"]),
        "overall": pick(&figures[0], &CONVERSION_FIELDS),
        "goals": listed,
        "ecommerce": ecommerce,
    });
    if let Some(segment) = segment {
        out["segment"] = Value::String(segment.to_owned());
    }
    structured(&out)
}

/// What `manageGoals` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum GoalAction {
    Create,
    Update,
    Delete,
}

/// What a goal matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MatchAttribute {
    Url,
    Title,
    File,
    ExternalWebsite,
    Manually,
    EventCategory,
    EventAction,
    EventName,
    VisitDuration,
    VisitTotalActions,
    VisitTotalPageviews,
}

impl MatchAttribute {
    /// Every attribute, by Matomo's name.
    const ALL: [(&'static str, Self); 11] = [
        ("url", Self::Url),
        ("title", Self::Title),
        ("file", Self::File),
        ("external_website", Self::ExternalWebsite),
        ("manually", Self::Manually),
        ("event_category", Self::EventCategory),
        ("event_action", Self::EventAction),
        ("event_name", Self::EventName),
        ("visit_duration", Self::VisitDuration),
        ("visit_total_actions", Self::VisitTotalActions),
        ("visit_total_pageviews", Self::VisitTotalPageviews),
    ];

    /// The name Matomo gives it.
    fn as_str(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(_, attribute)| *attribute == self)
            .map_or("url", |(name, _)| name)
    }

    /// The attribute Matomo's `name` names.
    fn named(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, attribute)| *attribute)
    }

    /// Whether it compares a number (`greater_than` only).
    fn is_numeric(self) -> bool {
        matches!(
            self,
            Self::VisitDuration | Self::VisitTotalActions | Self::VisitTotalPageviews
        )
    }
}

/// `manageGoals`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ManageGoalsInput {
    site_id: Option<Id>,
    action: GoalAction,
    goal_id: Option<Id>,
    name: Option<String>,
    description: Option<String>,
    match_attribute: Option<MatchAttribute>,
    pattern: Option<String>,
    pattern_type: Option<String>,
    case_sensitive: Option<bool>,
    revenue: Option<f64>,
    allow_multiple: Option<bool>,
    use_event_value_as_revenue: Option<bool>,
}

/// A goal's definition, as `addGoal` and `updateGoal` take it.
#[derive(Debug, Clone, PartialEq)]
struct Goal {
    name: String,
    description: String,
    match_attribute: MatchAttribute,
    pattern: String,
    pattern_type: String,
    case_sensitive: bool,
    revenue: f64,
    allow_multiple: bool,
    event_value_as_revenue: bool,
}

impl Goal {
    /// The goal Matomo answered with.
    fn read(goal: &Value) -> Self {
        Self {
            name: value::text(&goal["name"]),
            description: value::text(&goal["description"]),
            match_attribute: MatchAttribute::named(&value::text(&goal["match_attribute"]))
                .unwrap_or(MatchAttribute::Manually),
            pattern: value::text(&goal["pattern"]),
            pattern_type: value::text(&goal["pattern_type"]),
            case_sensitive: value::flag(&goal["case_sensitive"]),
            revenue: value::float(&goal["revenue"]).unwrap_or(0.0),
            allow_multiple: value::flag(&goal["allow_multiple"]),
            event_value_as_revenue: value::flag(&goal["event_value_as_revenue"]),
        }
    }

    /// The goal with the fields `input` gives changed.
    fn with(mut self, input: &ManageGoalsInput) -> Self {
        if let Some(name) = &input.name {
            name.trim().clone_into(&mut self.name);
        }
        if let Some(description) = &input.description {
            self.description.clone_from(description);
        }
        if let Some(attribute) = input.match_attribute {
            self.match_attribute = attribute;
        }
        if let Some(pattern) = &input.pattern {
            self.pattern.clone_from(pattern);
        }
        if let Some(pattern_type) = &input.pattern_type {
            self.pattern_type = pattern_type.trim().to_lowercase();
        }
        self.case_sensitive = input.case_sensitive.unwrap_or(self.case_sensitive);
        self.revenue = input.revenue.unwrap_or(self.revenue);
        self.allow_multiple = input.allow_multiple.unwrap_or(self.allow_multiple);
        self.event_value_as_revenue = input
            .use_event_value_as_revenue
            .unwrap_or(self.event_value_as_revenue);
        self
    }

    /// Checks the goal as Matomo would, before it is sent.
    fn check(&self) -> Result<(), Failure> {
        if self.name.is_empty() {
            return Err(invalid("a goal needs a name"));
        }
        let manual = self.match_attribute == MatchAttribute::Manually;
        if !manual && self.pattern.trim().is_empty() {
            return Err(invalid(
                "a goal needs a pattern unless matchAttribute is manually",
            ));
        }
        let allowed: &[&str] = if self.match_attribute.is_numeric() {
            &["greater_than"]
        } else {
            &["contains", "exact", "regex"]
        };
        if !manual && !allowed.contains(&self.pattern_type.as_str()) {
            return Err(invalid(format!(
                "patternType {:?} does not go with matchAttribute {}: use {}",
                self.pattern_type,
                self.match_attribute.as_str(),
                allowed.join(" or ")
            )));
        }
        if self.pattern_type == "exact"
            && matches!(
                self.match_attribute,
                MatchAttribute::Url | MatchAttribute::File | MatchAttribute::ExternalWebsite
            )
            && !self.pattern.starts_with("http")
        {
            return Err(invalid(
                "an exact URL pattern must be a full URL starting with http:// or https://",
            ));
        }
        if self.revenue < 0.0 {
            return Err(invalid("revenue must be 0 or more"));
        }
        Ok(())
    }

    /// The parameters of `addGoal` and `updateGoal`, after `site` (and the
    /// goal's id).
    fn params(&self, mut query: Params) -> Params {
        let flag = |on: bool| if on { "1" } else { "0" }.to_owned();
        let manual = self.match_attribute == MatchAttribute::Manually;
        let (pattern, pattern_type) = if manual {
            (String::new(), String::new())
        } else {
            (self.pattern.clone(), self.pattern_type.clone())
        };
        query.extend(params([
            ("name", self.name.clone()),
            ("matchAttribute", self.match_attribute.as_str().to_owned()),
            ("pattern", pattern),
            ("patternType", pattern_type),
            ("caseSensitive", flag(self.case_sensitive)),
            ("revenue", self.revenue.to_string()),
            (
                "allowMultipleConversionsPerVisit",
                flag(self.allow_multiple),
            ),
            ("description", self.description.clone()),
            ("useEventValueAsRevenue", flag(self.event_value_as_revenue)),
        ]));
        query
    }

    /// The goal as the tool answers it.
    fn json(&self, id: u64) -> Value {
        json!({
            "goalId": id,
            "name": self.name,
            "description": self.description,
            "matchAttribute": self.match_attribute.as_str(),
            "pattern": self.pattern,
            "patternType": self.pattern_type,
            "caseSensitive": self.case_sensitive,
            "allowMultiple": self.allow_multiple,
            "defaultRevenue": self.revenue,
            "useEventValueAsRevenue": self.event_value_as_revenue,
        })
    }
}

/// Creates, changes or deletes a goal.
pub(crate) fn manage_goals(
    client: &mut Client<'_, impl Transport>,
    input: &ManageGoalsInput,
) -> Result<ToolResponse, Failure> {
    let goal_id = input
        .goal_id
        .as_ref()
        .map(|id| id.parse("goalId"))
        .transpose()?;
    match (input.action, goal_id) {
        (GoalAction::Create, Some(_)) => {
            return Err(invalid("create makes a new goal: leave goalId out"));
        }
        (GoalAction::Update | GoalAction::Delete, None) => {
            return Err(invalid(
                "update and delete need goalId (getGoals lists them)",
            ));
        }
        _ => {}
    }
    let created = if input.action == GoalAction::Create {
        let attribute = input.match_attribute.unwrap_or(MatchAttribute::Manually);
        let blank = Goal {
            name: String::new(),
            description: String::new(),
            match_attribute: attribute,
            pattern: String::new(),
            pattern_type: if attribute.is_numeric() {
                "greater_than"
            } else {
                "contains"
            }
            .to_owned(),
            case_sensitive: false,
            revenue: 0.0,
            allow_multiple: false,
            event_value_as_revenue: false,
        };
        let goal = blank.with(input);
        if input.match_attribute.is_none() {
            return Err(invalid(
                "create needs matchAttribute (url, title, event_category… or manually)",
            ));
        }
        goal.check()?;
        Some(goal)
    } else {
        None
    };
    let site = client.site(input.site_id.as_ref())?;
    let id = params([("idSite", site.to_string())]);
    if let Some(goal) = created {
        let answer = client.call("Goals.addGoal", &goal.params(id))?;
        let goal_id = value::int(&answer["value"])
            .and_then(|id| u64::try_from(id).ok())
            .ok_or_else(|| upstream("no id for the new goal"))?;
        return structured(&json!({
            "action": "create",
            "siteId": site,
            "goal": goal.json(goal_id),
        }));
    }
    let goal_id = goal_id.unwrap_or_default();
    let mut target = id;
    target.push(("idGoal".to_owned(), goal_id.to_string()));
    let current = client.call("Goals.getGoal", &target)?;
    if !current.is_object() {
        return Err(api_error(format!(
            "Matomo has no goal {goal_id} on site {site} (getGoals lists them)"
        )));
    }
    if input.action == GoalAction::Delete {
        client.call("Goals.deleteGoal", &target)?;
        return structured(&json!({
            "action": "delete",
            "siteId": site,
            "goal": Goal::read(&current).json(goal_id),
        }));
    }
    let goal = Goal::read(&current).with(input);
    goal.check()?;
    client.call("Goals.updateGoal", &goal.params(target))?;
    structured(&json!({
        "action": "update",
        "siteId": site,
        "goal": goal.json(goal_id),
    }))
}

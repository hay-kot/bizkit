//! The analytics module's API types.

use bizkit_core::ids::ProjectId;
use bizkit_core::time::UnixMillis;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

bizkit_core::id_type!(GoalId, "The ID of an analytics goal.");
bizkit_core::id_type!(FunnelId, "The ID of an analytics funnel.");
bizkit_core::id_type!(PersonId, "The ID of an identified person in analytics.");
bizkit_core::id_type!(InsightId, "The ID of a saved analytics insight.");
bizkit_core::id_type!(DashboardId, "The ID of an analytics dashboard.");

pub use bizkit_core::time::{BadDay, Day};

/// What the snippet may store in a visitor's browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum IdentityMode {
    /// Nothing. Visitors are a daily hash, and `identify` is ignored.
    #[default]
    Cookieless,
    /// An anonymous ID, only once the site calls `identify`.
    AfterIdentify,
    /// An anonymous ID from the first pageview. For sites that collect consent.
    Always,
}

impl IdentityMode {
    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cookieless => "cookieless",
            Self::AfterIdentify => "after_identify",
            Self::Always => "always",
        }
    }

    /// Reads the stored text; unknown text is the safest mode.
    #[must_use]
    pub fn from_stored(text: &str) -> Self {
        match text {
            "after_identify" => Self::AfterIdentify,
            "always" => Self::Always,
            _ => Self::Cookieless,
        }
    }
}

/// A project's analytics settings and snippet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Site {
    /// The project it belongs to.
    pub project_id: ProjectId,
    /// The public key in the snippet tag.
    pub key: String,
    /// The `<script>` tag to add to every page.
    pub snippet: String,
    /// Hostnames the snippet may send from, exact or `*.example.com`. Empty
    /// means any host.
    pub hostnames: Vec<String>,
    /// What the snippet may store in a visitor's browser.
    pub identity_mode: IdentityMode,
    /// Whether any event has arrived yet.
    pub has_events: bool,
    /// When analytics was turned on.
    pub created_at: UnixMillis,
    /// When its settings last changed.
    pub updated_at: UnixMillis,
}

/// What a goal matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum GoalKind {
    /// A pageview of exactly this path.
    Page,
    /// A custom event with exactly this name.
    Event,
}

impl GoalKind {
    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Event => "event",
        }
    }

    /// Reads the stored text.
    #[must_use]
    pub fn from_stored(text: &str) -> Self {
        if text == "event" { Self::Event } else { Self::Page }
    }
}

/// A page or event that counts as a conversion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Goal {
    /// The goal ID.
    pub id: GoalId,
    /// The project it belongs to.
    pub project_id: ProjectId,
    /// The display name.
    pub name: String,
    /// What it matches.
    pub kind: GoalKind,
    /// The page path (`/signup/done`) or event name (`signup_completed`).
    #[serde(rename = "match")]
    pub matches: String,
    /// When it was created.
    pub created_at: UnixMillis,
}

/// A project's goals.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct GoalList {
    /// Sorted by name.
    pub items: Vec<Goal>,
}

/// What a breakdown groups by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Dimension {
    /// Page path. Pageviews only.
    Page,
    /// The linking site; empty for direct traffic. Pageviews only.
    Referrer,
    /// `utm_source` (or `ref`). Pageviews only.
    UtmSource,
    /// `utm_medium`. Pageviews only.
    UtmMedium,
    /// `utm_campaign`. Pageviews only.
    UtmCampaign,
    /// ISO country code; empty when unknown. Pageviews only.
    Country,
    /// `desktop`, `mobile` or `tablet`. Pageviews only.
    Device,
    /// Browser family. Pageviews only.
    Browser,
    /// OS family. Pageviews only.
    Os,
    /// Custom event name. Custom events only.
    Event,
    /// Each goal, with conversions and conversion rate.
    Goal,
}

impl Dimension {
    /// Every dimension the daily rollup stores. Goals read the page and
    /// event rows.
    pub const ROLLED: [Self; 10] = [
        Self::Page,
        Self::Referrer,
        Self::UtmSource,
        Self::UtmMedium,
        Self::UtmCampaign,
        Self::Country,
        Self::Device,
        Self::Browser,
        Self::Os,
        Self::Event,
    ];

    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Referrer => "referrer",
            Self::UtmSource => "utm_source",
            Self::UtmMedium => "utm_medium",
            Self::UtmCampaign => "utm_campaign",
            Self::Country => "country",
            Self::Device => "device",
            Self::Browser => "browser",
            Self::Os => "os",
            Self::Event => "event",
            Self::Goal => "goal",
        }
    }
}

/// Counts over a date range. Visitors are summed over days, because the
/// visitor hash changes every day.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Totals {
    /// Unique visitors, summed per day.
    pub visitors: i64,
    /// Pageviews.
    pub pageviews: i64,
    /// Custom events.
    pub events: i64,
    /// Goal conversions: unique visitors per day who reached a goal, over
    /// every goal.
    pub conversions: i64,
}

/// How long one chart point covers.
///
/// `week` is Monday to Sunday, UTC, and `month` a UTC calendar month.
/// Traffic reports and the explorer use `hour` and `day` only. A point that
/// starts before the range or ends after it counts only the days inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Interval {
    /// One hour.
    Hour,
    /// One UTC day.
    Day,
    /// Monday to Sunday, UTC.
    Week,
    /// One UTC calendar month.
    Month,
}

impl Interval {
    /// The name the insight SQL matches on.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Hour => "hour",
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
        }
    }
}

/// One chart point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SeriesPoint {
    /// When the hour or day starts.
    pub start: UnixMillis,
    /// Unique visitors.
    pub visitors: i64,
    /// Pageviews.
    pub pageviews: i64,
}

/// The Overview's tiles and chart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Summary {
    /// Counts for the range.
    pub totals: Totals,
    /// Counts for the previous period of the same length, when asked.
    pub previous: Option<Totals>,
    /// What one chart point covers: hours for a one-day range, else days.
    /// A one-day range past raw retention has one daily point.
    pub interval: Interval,
    /// Visitors and pageviews over the range, one point per interval.
    pub series: Vec<SeriesPoint>,
    /// The same for the previous period, when asked.
    pub previous_series: Option<Vec<SeriesPoint>>,
}

/// One row of a breakdown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct BreakdownRow {
    /// The page, source, country, event name or goal name. Empty means
    /// direct traffic or unknown.
    pub value: String,
    /// Unique visitors, summed per day. For goals, the conversions.
    pub visitors: i64,
    /// Pageviews.
    pub pageviews: i64,
    /// Custom events.
    pub events: i64,
    /// The goal, for the goal dimension.
    pub goal_id: Option<GoalId>,
    /// Conversions over unique visitors in the range, 0 to 1, for the goal
    /// dimension.
    pub conversion_rate: Option<f64>,
}

/// A breakdown, most visitors first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Breakdown {
    /// The rows.
    pub items: Vec<BreakdownRow>,
}

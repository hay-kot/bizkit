//! The mailing module's API types.

use bizkit_core::ids::ProjectId;
use bizkit_core::time::{Day, UnixMillis};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

bizkit_core::id_type!(ListId, "The ID of a mailing list.");
bizkit_core::id_type!(ContactId, "The ID of a contact on a mailing list.");
bizkit_core::id_type!(BroadcastId, "The ID of a broadcast.");
bizkit_core::id_type!(DeliveryId, "The ID of one sent or queued mail.");
bizkit_core::id_type!(SequenceId, "The ID of an email sequence.");
bizkit_core::id_type!(
    StepId,
    "The ID of a sequence step. It stays the same when the step is edited."
);
bizkit_core::id_type!(EnrollmentId, "The ID of a contact's run through a sequence.");

/// A contact attribute value: text, a number or a boolean.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AttributeValue {
    /// `true` or `false`.
    Bool(bool),
    /// A number.
    Number(serde_json::Number),
    /// Text.
    Text(String),
}

impl utoipa::PartialSchema for AttributeValue {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        use utoipa::openapi::schema::{SchemaType, Type};
        utoipa::openapi::ObjectBuilder::new()
            .schema_type(SchemaType::from_iter([Type::String, Type::Number, Type::Boolean]))
            .description(Some("A contact attribute value: text, a number or a boolean."))
            .into()
    }
}

impl ToSchema for AttributeValue {
    fn name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("AttributeValue")
    }
}

impl std::fmt::Display for AttributeValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bool(value) => write!(f, "{value}"),
            Self::Number(value) => write!(f, "{value}"),
            Self::Text(value) => f.write_str(value),
        }
    }
}

/// A contact's attributes by key. Keys are lower-case letters, digits and
/// `_`, starting with a letter.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Attributes(pub std::collections::BTreeMap<String, AttributeValue>);

impl utoipa::PartialSchema for Attributes {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        use utoipa::openapi::schema::{AdditionalProperties, Type};
        utoipa::openapi::ObjectBuilder::new()
            .schema_type(Type::Object)
            .additional_properties(Some(AdditionalProperties::RefOr(
                <AttributeValue as utoipa::PartialSchema>::schema(),
            )))
            .description(Some("A contact's attributes by key."))
            .into()
    }
}

impl ToSchema for Attributes {
    fn name() -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed("Attributes")
    }
}

/// One attribute test of a segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AttributeCondition {
    /// The attribute key.
    pub key: String,
    /// The value it must have, of the same type: text `"42"` doesn't
    /// match the number `42`.
    pub equals: AttributeValue,
}

/// Which subscribers of a list a broadcast goes to. Every part that is set
/// must match; an empty segment is every subscriber.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Segment {
    /// Subscribers with every one of these tags.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Subscribers whose attributes match each condition.
    #[serde(default)]
    pub attributes: Vec<AttributeCondition>,
    /// Subscribers who joined at or after this time.
    #[serde(default)]
    pub joined_after: Option<UnixMillis>,
    /// Subscribers who joined before this time.
    #[serde(default)]
    pub joined_before: Option<UnixMillis>,
}

/// How many subscribers a segment matches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Audience {
    /// The matching subscribers.
    pub subscribers: u64,
}

/// A mailing list. Contacts and their consent belong to one list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct MailingList {
    /// The list ID.
    pub id: ListId,
    /// The project it belongs to.
    pub project_id: ProjectId,
    /// The display name. Mail shows it in the header and footer.
    pub name: String,
    /// What subscribers get, for the team.
    pub description: Option<String>,
    /// New addresses from the API must confirm by mail before they get
    /// anything else. Addresses from forms always must.
    pub double_opt_in: bool,
    /// Text at the bottom of every mail, such as a postal address.
    pub footer: Option<String>,
    /// Forms whose submitters are added to the list.
    pub form_ids: Vec<String>,
    /// Whether the public archive shows the broadcasts marked `archived`.
    pub archive: bool,
    /// The public archive page; its RSS feed is `feed.xml` under it. Set
    /// even while the archive is off, so it can be shared before.
    pub archive_url: String,
    /// Contacts by status. Only on get.
    pub counts: Option<ContactCounts>,
    /// When it was created.
    pub created_at: UnixMillis,
    /// When its settings last changed.
    pub updated_at: UnixMillis,
}

/// Contacts of a list by status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
pub struct ContactCounts {
    /// Waiting to confirm.
    pub pending: u64,
    /// Getting mail.
    pub subscribed: u64,
    /// Opted out; they get no more mail from the list.
    pub unsubscribed: u64,
}

/// Lists of a workspace.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MailingListList {
    /// Sorted by name.
    pub items: Vec<MailingList>,
}

/// Where a contact stands with a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ContactStatus {
    /// Sent a confirm mail; gets nothing else until they confirm.
    Pending,
    /// Gets the list's mail.
    Subscribed,
    /// Opted out. Final: the address gets no more mail from this list.
    Unsubscribed,
}

impl ContactStatus {
    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Subscribed => "subscribed",
            Self::Unsubscribed => "unsubscribed",
        }
    }

    /// Parses the stored text.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "pending" => Some(Self::Pending),
            "subscribed" => Some(Self::Subscribed),
            "unsubscribed" => Some(Self::Unsubscribed),
            _ => None,
        }
    }
}

/// An address on a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Contact {
    /// The contact ID.
    pub id: ContactId,
    /// The list.
    pub list_id: ListId,
    /// The address, in lower case.
    pub email: String,
    /// A display name for `{{ name }}`.
    pub name: Option<String>,
    /// Labels for sending to part of a list.
    pub tags: Vec<String>,
    /// Values for `{{ attr.key }}` merge fields and segments.
    pub attributes: Attributes,
    /// Where the contact stands.
    pub status: ContactStatus,
    /// How the address arrived: `api`, `admin`, `seed` or `form:<form id>`.
    pub source: String,
    /// When they confirmed, or were added without confirming.
    pub subscribed_at: Option<UnixMillis>,
    /// When they opted out.
    pub unsubscribed_at: Option<UnixMillis>,
    /// When the address arrived.
    pub created_at: UnixMillis,
    /// When the contact last changed.
    pub updated_at: UnixMillis,
}

/// A page of contacts, newest first.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ContactPage {
    /// The contacts.
    pub items: Vec<Contact>,
    /// Pass as `before` for the next page; absent on the last one.
    pub next_before: Option<ContactId>,
}

/// Where a broadcast stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BroadcastStatus {
    /// Editable; not sent.
    Draft,
    /// Queuing mail for the recipients.
    Sending,
    /// Every recipient's mail is queued or sent.
    Sent,
    /// A draft waiting for `send_at`. Cancel it to edit it again.
    Scheduled,
    /// Stopped after too many deliveries failed in a row; `pause_reason`
    /// says why. Resume sends the rest.
    Paused,
}

impl BroadcastStatus {
    /// The text, as stored for the first three. `scheduled` and `paused`
    /// are never stored: the API derives them from `send_at` and
    /// `paused_at`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Sending => "sending",
            Self::Sent => "sent",
            Self::Scheduled => "scheduled",
            Self::Paused => "paused",
        }
    }

    /// Parses the stored text.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "draft" => Some(Self::Draft),
            "sending" => Some(Self::Sending),
            "sent" => Some(Self::Sent),
            _ => None,
        }
    }
}

/// One mail to a list's subscribers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Broadcast {
    /// The broadcast ID.
    pub id: BroadcastId,
    /// The list it goes to.
    pub list_id: ListId,
    /// The subject line.
    pub subject: String,
    /// The body in Markdown. `{{ name }}`, `{{ email }}` and
    /// `{{ attr.key }}` are filled in.
    pub body_md: String,
    /// Which subscribers of the list get it.
    pub segment: Segment,
    /// Where it stands.
    pub status: BroadcastStatus,
    /// Subscribers it was queued for.
    pub recipients: u64,
    /// When sending started.
    pub sent_at: Option<UnixMillis>,
    /// When a scheduled broadcast starts sending.
    pub send_at: Option<UnixMillis>,
    /// When the breaker paused it.
    pub paused_at: Option<UnixMillis>,
    /// Shown in the list's public archive once it is sent, while the
    /// list's archive is on.
    pub archived: bool,
    /// Why it paused.
    pub pause_reason: Option<String>,
    /// Its deliveries by status; only when getting one broadcast.
    pub deliveries: Option<DeliveryCounts>,
    /// When it was created.
    pub created_at: UnixMillis,
    /// When it last changed.
    pub updated_at: UnixMillis,
}

/// A broadcast's deliveries by status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
pub struct DeliveryCounts {
    /// Waiting to go out, or retrying.
    pub queued: u64,
    /// Accepted by the mail server.
    pub sent: u64,
    /// Every attempt failed. "Resend to failed" queues these again.
    pub failed: u64,
    /// Not sent, because the contact left the list.
    pub skipped: u64,
    /// Sent, then reported as a permanent bounce by the provider.
    pub bounced: u64,
    /// Sent, then reported as spam by the recipient.
    pub complained: u64,
}

/// What "Resend to failed" did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ResendReport {
    /// Failed deliveries put back in the queue; 0 when none had failed.
    pub requeued: u64,
}

/// Broadcasts of a workspace.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BroadcastList {
    /// Newest first.
    pub items: Vec<Broadcast>,
}

/// What a delivery was for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryKind {
    /// The double opt-in mail.
    Confirm,
    /// A broadcast.
    Broadcast,
    /// A sequence step.
    Step,
    /// A test send to a workspace member.
    Test,
}

impl DeliveryKind {
    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Confirm => "confirm",
            Self::Broadcast => "broadcast",
            Self::Step => "step",
            Self::Test => "test",
        }
    }

    /// Parses the stored text.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "confirm" => Some(Self::Confirm),
            "broadcast" => Some(Self::Broadcast),
            "step" => Some(Self::Step),
            "test" => Some(Self::Test),
            _ => None,
        }
    }
}

/// Where a delivery stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryStatus {
    /// Waiting to be sent, or between attempts.
    Queued,
    /// The mail server took it.
    Sent,
    /// Every attempt failed; `error` says why.
    Failed,
    /// Not sent: the contact left the list first, or a script said skip.
    Skipped,
}

impl DeliveryStatus {
    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Sent => "sent",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
        }
    }

    /// Parses the stored text.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "queued" => Some(Self::Queued),
            "sent" => Some(Self::Sent),
            "failed" => Some(Self::Failed),
            "skipped" => Some(Self::Skipped),
            _ => None,
        }
    }
}

/// One mail the module sent or will send.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct MailDelivery {
    /// The delivery ID.
    pub id: DeliveryId,
    /// What it was for.
    pub kind: DeliveryKind,
    /// The contact, unless it was a test send or the contact was deleted.
    pub contact_id: Option<ContactId>,
    /// The broadcast, for broadcast and test sends.
    pub broadcast_id: Option<BroadcastId>,
    /// The enrollment, for sequence steps.
    pub enrollment_id: Option<EnrollmentId>,
    /// The sequence step, unless it was deleted.
    pub step_id: Option<StepId>,
    /// The recipient.
    pub to_email: String,
    /// The subject line.
    pub subject: String,
    /// Where it stands.
    pub status: DeliveryStatus,
    /// Why the last attempt failed, or why it was skipped.
    pub error: Option<String>,
    /// Attempts of the current send; a resend starts again from 1.
    pub attempts: u32,
    /// How often "Resend to failed" queued it again.
    pub resends: u32,
    /// When it was queued.
    pub created_at: UnixMillis,
    /// When the mail server took it.
    pub sent_at: Option<UnixMillis>,
    /// The provider's message ID, or the `Message-ID` bizkit set.
    pub provider_id: Option<String>,
    /// What the provider reported after sending, if anything.
    pub event: Option<DeliveryEvent>,
    /// When the provider reported `event`.
    pub event_at: Option<UnixMillis>,
    /// Whether it was sent with an open pixel and click-tracking links.
    pub tracked: bool,
    /// When the pixel first loaded. Approximate: mail apps and scanners
    /// that load images count as opens.
    pub opened_at: Option<UnixMillis>,
    /// When a tracked link was first followed. Scanners that follow links
    /// count too.
    pub clicked_at: Option<UnixMillis>,
}

/// What the mail provider reported about a sent mail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryEvent {
    /// The recipient's server refused it for good.
    Bounced,
    /// The recipient marked it as spam.
    Complained,
}

impl DeliveryEvent {
    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bounced => "bounced",
            Self::Complained => "complained",
        }
    }

    /// Parses the stored text.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "bounced" => Some(Self::Bounced),
            "complained" => Some(Self::Complained),
            _ => None,
        }
    }
}

/// Why an address is suppressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SuppressionReason {
    /// A mail to it bounced for good.
    Bounce,
    /// The recipient reported a mail as spam. It can't be removed.
    Complaint,
    /// A team member added it.
    Manual,
}

impl SuppressionReason {
    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bounce => "bounce",
            Self::Complaint => "complaint",
            Self::Manual => "manual",
        }
    }

    /// Parses the stored text.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "bounce" => Some(Self::Bounce),
            "complaint" => Some(Self::Complaint),
            "manual" => Some(Self::Manual),
            _ => None,
        }
    }
}

/// An address no list in the workspace mails.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Suppression {
    /// The address, lower case.
    pub email: String,
    /// Why it is suppressed.
    pub reason: SuppressionReason,
    /// The delivery that bounced or drew the complaint.
    pub delivery_id: Option<DeliveryId>,
    /// A team member's note, for manual entries.
    pub note: Option<String>,
    /// When it was added.
    pub created_at: UnixMillis,
}

/// A page of suppressions, by address.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SuppressionPage {
    /// The suppressions.
    pub items: Vec<Suppression>,
    /// Pass as `after` for the next page; absent on the last one.
    pub next_after: Option<String>,
}

/// A page of deliveries, newest first.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MailDeliveryPage {
    /// The deliveries.
    pub items: Vec<MailDelivery>,
    /// Pass as `before` for the next page; absent on the last one.
    pub next_before: Option<DeliveryId>,
}

/// A rendered mail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Preview {
    /// The subject line, with merge fields filled in.
    pub subject: String,
    /// The HTML part.
    pub html: String,
    /// The plain-text part.
    pub text: String,
}

/// A form a list can take addresses from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct MailingForm {
    /// The form's ID.
    pub id: String,
    /// The form's name.
    pub name: String,
}

/// The forms of a project, for linking them to a list.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MailingFormList {
    /// Sorted by name. Empty when the forms module isn't installed.
    pub items: Vec<MailingForm>,
}

/// What enrolls contacts in a sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SequenceTrigger {
    /// Contacts who become subscribed to the list after the sequence exists.
    OnJoin,
    /// Only `mailing.enrollments.create`.
    Manual,
}

impl SequenceTrigger {
    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OnJoin => "on_join",
            Self::Manual => "manual",
        }
    }

    /// Parses the stored text.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "on_join" => Some(Self::OnJoin),
            "manual" => Some(Self::Manual),
            _ => None,
        }
    }
}

/// One mail of a sequence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SequenceStep {
    /// The step ID. Edits keep it, so a contact never gets a step twice.
    pub id: StepId,
    /// Its place in the sequence, from 0.
    pub position: u32,
    /// Hours to wait after enrolling (first step) or after the step before.
    pub delay_hours: u32,
    /// The subject line.
    pub subject: String,
    /// The body in Markdown. `{{ name }}` and `{{ email }}` are filled in.
    pub body_md: String,
}

/// Enrollments of a sequence by status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
pub struct EnrollmentCounts {
    /// Still getting steps.
    pub active: u64,
    /// Got every step.
    pub completed: u64,
    /// Taken out of the sequence by the team.
    pub exited: u64,
    /// Left the list.
    pub unsubscribed: u64,
}

/// A sequence's numbers over a range of UTC days. Every count comes from
/// the enrollments and send log mailing keeps, so erasing an address takes
/// its runs and mails out of every range.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SequenceReport {
    /// Counts for the range.
    pub totals: SequenceTotals,
    /// Counts for the same number of days before the range, when asked.
    pub previous: Option<SequenceTotals>,
    /// One point per UTC day of the range.
    pub series: Vec<SequencePoint>,
    /// The current steps in order, for the runs started in the range.
    pub steps: Vec<StepReach>,
    /// Runs in the sequence now, whatever the range.
    pub active: u64,
    /// Whether bounce and complaint events can arrive for this workspace's
    /// mail. They come only from Mailgun's signed webhook; without a signing
    /// key `bounced` and `complained` stay 0 and mean nothing.
    pub events_reported: bool,
}

/// A sequence's counts over a range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
pub struct SequenceTotals {
    /// Runs that started (contacts enrolled).
    pub started: u64,
    /// Step mails sent.
    pub sent: u64,
    /// Step mails that failed for good, counted on the day they were queued.
    pub failed: u64,
    /// Steps skipped (by the step condition, or because the contact can't
    /// get mail), counted on the day they were queued.
    pub skipped: u64,
    /// Of the step mails sent in the range, those the provider reported as
    /// hard bounces, whenever the report came.
    pub bounced: u64,
    /// Of the step mails sent in the range, those the recipient marked as spam.
    pub complained: u64,
    /// Of the step mails sent in the range, those sent with tracking.
    pub tracked: u64,
    /// Of the tracked step mails sent in the range, those opened, whenever.
    /// Approximate: mail apps and scanners that load images count.
    pub opened: u64,
    /// Of the tracked step mails sent in the range, those with a followed
    /// link, whenever. Scanners that follow links count too.
    pub clicked: u64,
    /// Of the runs started in the range, those whose contact reached the
    /// sequence's goal within its window, whenever. 0 without a goal.
    pub converted: u64,
}

/// One UTC day of a sequence report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SequencePoint {
    /// The day.
    pub day: Day,
    /// Runs started that day.
    pub started: u64,
    /// Step mails sent that day.
    pub sent: u64,
    /// Step mails that failed that day.
    pub failed: u64,
    /// Of the step mails sent that day, those opened since.
    pub opened: u64,
    /// Of the step mails sent that day, those with a followed link since.
    pub clicked: u64,
    /// Of the runs started that day, those that reached the sequence's goal
    /// in its window since.
    pub converted: u64,
}

/// How far the runs started in a range got through one step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct StepReach {
    /// The step.
    pub step_id: StepId,
    /// Its place in the sequence, from 0.
    pub position: u32,
    /// Its subject line.
    pub subject: String,
    /// Runs started in the range whose mail for the step was sent, failed or skipped.
    pub reached: u64,
    /// Of those, the runs whose mail for this step was sent.
    pub sent: u64,
    /// Of those, the runs that opened the step's tracked mail.
    pub opened: u64,
    /// Of those, the runs that followed a link of the step's tracked mail.
    pub clicked: u64,
    /// Runs started in the range that reached the goal with this step's
    /// mail the last one sent to them before it (last touch).
    pub converted: u64,
    /// Active runs waiting for this step now, whatever the range.
    pub waiting: u64,
}

/// Timed mails that each enrolled contact of a list gets in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Sequence {
    /// The sequence ID.
    pub id: SequenceId,
    /// The list whose contacts it mails.
    pub list_id: ListId,
    /// The name, for the team.
    pub name: String,
    /// What enrolls contacts.
    pub trigger: SequenceTrigger,
    /// Whether new contacts enroll. Running enrollments go on either way.
    pub enabled: bool,
    /// Whether step mails carry an open pixel and click-tracking links.
    /// Contacts who turned tracking off get untracked mail either way.
    pub tracking: bool,
    /// The analytics goal of the list's project that counts as converting:
    /// a run converts when an analytics person whose `email` trait is the
    /// contact's address reaches it within `goal_window_days` after the run
    /// started. Changing it starts the count over. Analytics reports a goal
    /// once per person and UTC day, so a run that starts after its contact
    /// reached the goal that day converts on a later day's goal only.
    pub goal_id: Option<String>,
    /// Days after a run starts that a goal still counts, 1-90.
    pub goal_window_days: u32,
    /// The steps in order.
    pub steps: Vec<SequenceStep>,
    /// Enrollments by status; only when getting one sequence.
    pub enrollments: Option<EnrollmentCounts>,
    /// When it was created.
    pub created_at: UnixMillis,
    /// When it last changed.
    pub updated_at: UnixMillis,
}

/// Sequences of a workspace.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SequenceList {
    /// Sorted by name.
    pub items: Vec<Sequence>,
}

/// Where a contact's run through a sequence stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum EnrollmentStatus {
    /// Waiting for the next step.
    Active,
    /// Every step was sent or skipped.
    Completed,
    /// Taken out by the team; gets no more steps.
    Exited,
    /// The contact unsubscribed; gets no more steps.
    Unsubscribed,
}

impl EnrollmentStatus {
    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Completed => "completed",
            Self::Exited => "exited",
            Self::Unsubscribed => "unsubscribed",
        }
    }

    /// Parses the stored text.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "active" => Some(Self::Active),
            "completed" => Some(Self::Completed),
            "exited" => Some(Self::Exited),
            "unsubscribed" => Some(Self::Unsubscribed),
            _ => None,
        }
    }
}

/// One contact's run through a sequence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Enrollment {
    /// The enrollment ID.
    pub id: EnrollmentId,
    /// The sequence.
    pub sequence_id: SequenceId,
    /// The contact.
    pub contact_id: ContactId,
    /// The contact's address.
    pub email: String,
    /// Where it stands.
    pub status: EnrollmentStatus,
    /// Current steps of the sequence it got, sent or skipped.
    pub steps_done: u32,
    /// When the next step is due, while active.
    pub next_run_at: Option<UnixMillis>,
    /// When it reached the sequence's current goal, within its current window.
    pub converted_at: Option<UnixMillis>,
    /// When the contact enrolled.
    pub created_at: UnixMillis,
    /// When it last changed.
    pub updated_at: UnixMillis,
}

/// A page of enrollments, newest first.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EnrollmentPage {
    /// The enrollments.
    pub items: Vec<Enrollment>,
    /// Pass as `before` for the next page; absent on the last one.
    pub next_before: Option<EnrollmentId>,
}

/// A list an exported address is on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AddressList {
    /// The list ID.
    pub id: ListId,
    /// The project it belongs to.
    pub project_id: ProjectId,
    /// The list name.
    pub name: String,
}

/// Everything mailing holds on one address in a workspace.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AddressExport {
    /// The address, lower case.
    pub email: String,
    /// The address was erased: a hashed record keeps it from mail and lists.
    pub erased: bool,
    /// Its suppression, when it has one.
    pub suppression: Option<Suppression>,
    /// The lists of its contact rows.
    pub lists: Vec<AddressList>,
    /// Its contact rows, one per list.
    pub contacts: Vec<Contact>,
    /// Its sequence runs.
    pub enrollments: Vec<Enrollment>,
    /// Every mail queued or sent to it, test sends included, newest first,
    /// with the first open and click of tracked sequence mail.
    pub deliveries: Vec<MailDelivery>,
    /// When it turned open and click tracking off on the manage page.
    pub tracking_off_at: Option<UnixMillis>,
}

/// What an erase removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ErasedAddress {
    /// Contact rows deleted, with their sequence runs.
    pub contacts: u64,
    /// Deliveries deleted from the send log.
    pub deliveries: u64,
    /// A suppression row was replaced by the hashed record.
    pub suppression: bool,
    /// Its choice to turn tracking off was deleted. The address can't be
    /// mailed again, so nothing tracks it.
    pub tracking_optout: bool,
}

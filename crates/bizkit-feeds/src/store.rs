//! Feed and event rows. Every function takes the project scope and filters
//! on its workspace, except the two lookups that start from a key.

mod cursors;
mod events;
mod feeds;
mod rejections;
mod sources;

pub(crate) use self::cursors::{get_cursor, put_cursor};
pub(crate) use self::events::{
    Appended, append_event, bounds, delete_events_before, feeds_with_age_retention, list_events,
    prune_by_count,
};
pub(crate) use self::feeds::{
    NewFeed, create_feed, delete_feed, find_by_id, find_by_public_key, find_in_workspace, get_feed,
    list_feeds, rotate_key, save_feed,
};
pub(crate) use self::rejections::{list_rejections, record_rejection};
pub(crate) use self::sources::{
    add_source, feeds_of_source, list_for_feed, remove_source, remove_source_everywhere,
};

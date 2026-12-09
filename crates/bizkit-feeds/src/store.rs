//! Feed and event rows. Every function takes the project scope and filters
//! on its workspace, except the two lookups that start from a key.

mod events;
mod feeds;

pub(crate) use self::events::{Appended, append_event, list_events, oldest_seq};
pub(crate) use self::feeds::{
    NewFeed, create_feed, delete_feed, find_by_id, find_by_public_key, get_feed, list_feeds,
    save_feed,
};

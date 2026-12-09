//! Background jobs and events. The `jobs` table is the outbox: jobs and event
//! deliveries are rows written in the same transaction as the change that
//! caused them, so they run if and only if it commits.

mod bus;
mod handlers;
mod job;
mod periodic;
mod store;
mod worker;

pub use self::bus::{Bus, Enqueue, EventFanOut};
pub use self::handlers::delivery_kind;
pub(crate) use self::handlers::{Handlers, check_lane_owner};
pub use self::job::{
    Event, Job, JobCtx, JobHandler, Lane, MAX_TIMEOUT, PeriodicCtx, PeriodicHandler, Subscriber,
};
pub use self::worker::{RunStats, Worker};

#[cfg(test)]
mod tests;

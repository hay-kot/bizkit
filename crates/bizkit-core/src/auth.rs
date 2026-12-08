//! Credentials: random secrets, their hashes and API token formats.

mod secret;
mod token;

pub use self::secret::{hash_secret, random_secret};
pub use self::token::{API_TOKEN_PREFIX, NewToken};

//! Feature modules plug in through [`Module`]. Core registers through it too.

mod context;
mod definition;
mod public;

pub use self::context::ModuleContext;
pub(crate) use self::context::{ModuleRoutes, Registration, register_all};
pub use self::definition::Module;
pub(crate) use self::public::PublicRoutes;
pub use self::public::{PublicOwner, PublicResolver, PublicTarget};

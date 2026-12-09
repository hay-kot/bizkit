//! Script and run rows. Every function takes the project scope and
//! filters on its workspace.

#[cfg(test)]
mod owner_migration_tests;
mod runs;
mod scripts;
mod tests;

pub(crate) use self::runs::{get_run, list_runs, record_run};
pub(crate) use self::scripts::{
    NewScript, Owner, ScriptPatch, create_script, delete_for_owner, delete_script, enabled_id,
    get_runnable, get_script, list_scripts, sync_script, update_script,
};
pub(crate) use self::tests::{get_cases, put_cases};

/// Why a script could not be saved.
#[derive(Debug)]
pub(crate) enum SaveError {
    /// The item already has a script on the hook point.
    OwnerHookTaken,
    /// The database failed.
    Db(sqlx::Error),
}

impl From<sqlx::Error> for SaveError {
    fn from(err: sqlx::Error) -> Self {
        Self::Db(err)
    }
}

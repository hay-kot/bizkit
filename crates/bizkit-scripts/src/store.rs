//! Script, target and run rows. Every function takes the project scope and
//! filters on its workspace.

mod runs;
mod scripts;
mod targets;

pub(crate) use self::runs::{get_run, list_runs, record_run};
pub(crate) use self::scripts::{
    NewScript, ScriptPatch, create_script, delete_script, enabled_ids, get_runnable, get_script,
    list_scripts, sync_script, update_script,
};

/// Why a script could not be saved.
#[derive(Debug)]
pub(crate) enum SaveError {
    /// Another sync script has the same hook point and target. The text says
    /// which.
    SyncConflict(String),
    /// The database failed.
    Db(sqlx::Error),
}

impl From<sqlx::Error> for SaveError {
    fn from(err: sqlx::Error) -> Self {
        Self::Db(err)
    }
}

//! The `extraBinPaths` and `extraEnv` an `updateConfig` hook returned.

use miette::{
    IntoDiagnostic,
    Result,
    WrapErr,
};
use pnpm_config::Config;
use serde_json::Value;
use std::{
    collections::HashMap,
    path::PathBuf,
};

pub(super) struct HookExecutionChanges {
    changed_extra_bin_paths: Option<Vec<PathBuf>>,
    changed_extra_env: Option<HashMap<String, String>>,
}

/// `extraBinPaths` / `extraEnv` aren't `WorkspaceSettings` fields, so
/// `from_value(delta)` ignores them. The hook's values are pulled out
/// first and assigned directly.
pub(super) fn hook_execution_changes(delta: &Value) -> Result<HookExecutionChanges> {
    let changed_extra_bin_paths = delta
        .get("extraBinPaths")
        .cloned()
        .map(serde_json::from_value::<Vec<PathBuf>>)
        .transpose()
        .into_diagnostic()
        .wrap_err("the updateConfig hook produced an invalid extraBinPaths value")?;
    let changed_extra_env = delta
        .get("extraEnv")
        .cloned()
        .map(serde_json::from_value::<HashMap<String, String>>)
        .transpose()
        .into_diagnostic()
        .wrap_err("the updateConfig hook produced an invalid extraEnv value")?;
    Ok(HookExecutionChanges { changed_extra_bin_paths, changed_extra_env })
}

pub(super) fn apply_hook_execution_changes(
    config: &mut Config,
    changes: HookExecutionChanges,
    script_shell_deleted: bool,
) {
    if script_shell_deleted {
        config.script_shell = None;
    }
    if let Some(extra_bin_paths) = changes.changed_extra_bin_paths {
        config.extra_bin_paths = extra_bin_paths;
    }
    if let Some(extra_env) = changes.changed_extra_env {
        config.extra_env = extra_env;
    }
}

use super::super::{
    settings::WorkspaceSettings,
    workspace_section::{
        CopyLocalDeps,
        WorkspaceSectionSettings,
    },
};
use crate::{
    Config,
    LinkWorkspacePackages,
};
use pretty_assertions::assert_eq;
use serde_json::json;
use std::path::Path;

fn apply(yaml: &str) -> Config {
    let settings: WorkspaceSettings = serde_saphyr::from_str(yaml).unwrap();
    let mut config = Config::new();
    settings.apply_to(&mut config, Path::new("/workspace"));
    config
}

#[test]
fn local_resolution_sets_both_flat_settings() {
    for (value, link, prefer) in [
        ("explicit", LinkWorkspacePackages::Off, false),
        ("prefer", LinkWorkspacePackages::DirectOnly, true),
        ("implicit", LinkWorkspacePackages::DirectOnly, false),
        ("{mode: explicit, transitive: false}", LinkWorkspacePackages::Off, false),
        ("{mode: prefer}", LinkWorkspacePackages::DirectOnly, true),
        ("{mode: prefer, transitive: true}", LinkWorkspacePackages::Deep, true),
        ("{mode: implicit, transitive: true}", LinkWorkspacePackages::Deep, false),
    ] {
        let config = apply(&format!(
            "workspace: {{localResolution: {value}}}\nlinkWorkspacePackages: deep\npreferWorkspacePackages: {}\n",
            !prefer,
        ));
        assert_eq!(config.link_workspace_packages, link, "{value}");
        assert_eq!(config.prefer_workspace_packages, prefer, "{value}");
    }
}

#[test]
fn cycles_sets_both_flat_settings() {
    for (value, ignore, disallow) in
        [("warn", false, false), ("ignore", true, false), ("error", false, true)]
    {
        let config = apply(&format!(
            "workspace: {{cycles: {value}}}\nignoreWorkspaceCycles: {}\ndisallowWorkspaceCycles: {}\n",
            !ignore, !disallow,
        ));
        assert_eq!(config.ignore_workspace_cycles, ignore, "{value}");
        assert_eq!(config.disallow_workspace_cycles, disallow, "{value}");
    }
}

#[test]
fn add_to_root_sets_the_root_check() {
    for (value, ignore, warn) in
        [("error", false, false), ("warn", false, true), ("allow", true, false)]
    {
        let config = apply(&format!(
            "workspace: {{addToRoot: {value}}}\nignoreWorkspaceRootCheck: {}\n",
            !ignore,
        ));
        assert_eq!(config.ignore_workspace_root_check, ignore, "{value}");
        assert_eq!(config.warn_on_add_to_workspace_root, warn, "{value}");
    }
}

#[test]
fn copy_local_deps_sets_both_flat_settings_and_ignores_markers() {
    for (value, inject, dedupe) in
        [("never", false, true), ("when-peers-differ", true, true), ("always", true, false)]
    {
        let config = apply(&format!(
            "workspace: {{copyLocalDeps: {value}}}\ninjectWorkspacePackages: {}\ndedupeInjectedDeps: {}\n",
            !inject, !dedupe,
        ));
        assert_eq!(config.inject_workspace_packages, inject, "{value}");
        assert_eq!(config.dedupe_injected_deps, dedupe, "{value}");
        assert!(config.ignore_injected_markers, "{value}");
    }
}

#[test]
fn unset_workspace_fields_keep_flat_settings() {
    let config = apply(
        "workspace: {syncCopiedDepsAfterScripts: [build]}\nlinkWorkspacePackages: true\nignoreWorkspaceCycles: true\ninjectWorkspacePackages: true\nsyncInjectedDepsAfterScripts: [compile]\n",
    );
    assert_eq!(config.sync_injected_deps_after_scripts, ["build"]);
    assert_eq!(config.link_workspace_packages, LinkWorkspacePackages::DirectOnly);
    assert!(config.ignore_workspace_cycles);
    assert!(config.inject_workspace_packages);
    assert!(!config.ignore_injected_markers);
}

#[test]
fn a_loaded_manifest_keeps_the_fields_without_an_equal_flat_setting() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("pnpm-workspace.yaml"),
        "workspace:\n  addToRoot: warn\n  copyLocalDeps: never\n",
    )
    .unwrap();
    let config = Config::default().current::<crate::Host>(dir.path()).unwrap();
    assert!(config.warn_on_add_to_workspace_root);
    assert!(config.ignore_injected_markers);
}

#[test]
fn workspace_section_is_cleared_from_the_global_config() {
    let mut settings: WorkspaceSettings =
        serde_saphyr::from_str("workspace: {copyLocalDeps: always, cycles: error}").unwrap();
    settings.clear_workspace_only_fields();
    assert_eq!(settings, WorkspaceSettings::default());
}

#[test]
fn workspace_section_rejects_invalid_values() {
    for value in [
        "true",
        "{localResolution: newest}",
        "{localResolution: true}",
        "{localResolution: {transitive: true}}",
        "{localResolution: {mode: prefer, deep: true}}",
        "{cycles: false}",
        "{addToRoot: ignore}",
        "{copyLocalDeps: sometimes}",
        "{syncCopiedDepsAfterScripts: build}",
        "{concurrency: 4}",
    ] {
        assert!(
            serde_saphyr::from_str::<WorkspaceSettings>(&format!("workspace: {value}")).is_err(),
            "{value}",
        );
    }
    let error = serde_saphyr::from_str::<WorkspaceSettings>(
        "workspace: {localResolution: {mode: explicit, transitive: true}}",
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("transitive: true needs mode: implicit"), "{error}");
}

#[test]
fn workspace_hook_delta_expands_into_flat_settings() {
    let mut delta = json!({
        "workspace": {"localResolution": "prefer", "cycles": null, "copyLocalDeps": "never"},
        "linkWorkspacePackages": "deep",
        "ignoreWorkspaceCycles": true,
    });
    let effects = WorkspaceSettings::expand_grouped_settings_delta(&mut delta).unwrap();
    assert_eq!(
        delta,
        json!({
            "linkWorkspacePackages": true,
            "preferWorkspacePackages": true,
            "ignoreWorkspaceCycles": null,
            "disallowWorkspaceCycles": null,
            "injectWorkspacePackages": false,
            "dedupeInjectedDeps": true,
        }),
    );
    let mut config = Config::new();
    effects.apply_to(&mut config);
    assert!(config.ignore_injected_markers);
    assert!(!config.warn_on_add_to_workspace_root);
}

#[test]
fn resetting_a_flat_setting_resets_what_the_section_added_to_it() {
    let defaults = Config::default();
    for key in ["workspace", "injectWorkspacePackages", "ignoreWorkspaceRootCheck"] {
        let mut config = apply("workspace: {copyLocalDeps: always, addToRoot: warn}");
        assert!(WorkspaceSettings::reset_setting_to_default::<crate::Host>(
            &mut config,
            &defaults,
            key,
            Path::new("/workspace"),
        ));
        assert_eq!(config.ignore_injected_markers, key == "ignoreWorkspaceRootCheck", "{key}");
        assert_eq!(config.warn_on_add_to_workspace_root, key == "injectWorkspacePackages", "{key}");
    }
}

#[test]
fn the_resolved_section_reports_no_copy_policy_while_markers_decide() {
    for (yaml, expected) in [
        ("hoist: true", None),
        ("injectWorkspacePackages: false", None),
        ("workspace: {copyLocalDeps: never}", Some(CopyLocalDeps::Never)),
        ("injectWorkspacePackages: true", Some(CopyLocalDeps::WhenPeersDiffer)),
        ("workspace: {copyLocalDeps: always}", Some(CopyLocalDeps::Always)),
    ] {
        let section = WorkspaceSectionSettings::from_resolved(&apply(yaml));
        assert_eq!(section.copy_local_deps, expected, "{yaml}");
    }
}

#[test]
fn a_flat_setting_of_a_higher_source_replaces_what_the_section_added() {
    let apply_over_section = |yaml: &str| {
        let mut config = apply("workspace: {copyLocalDeps: always, addToRoot: warn}");
        let settings: WorkspaceSettings = serde_saphyr::from_str(yaml).unwrap();
        settings.apply_to(&mut config, Path::new("/workspace"));
        (config.ignore_injected_markers, config.warn_on_add_to_workspace_root)
    };
    assert_eq!(apply_over_section("hoist: true"), (true, true));
    assert_eq!(apply_over_section("injectWorkspacePackages: false"), (false, true));
    assert_eq!(apply_over_section("ignoreWorkspaceRootCheck: false"), (true, false));
}

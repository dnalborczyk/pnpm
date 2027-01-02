use super::apply_entries;
use pnpm_config::Config;
use pnpm_workspace::{
    PackageEntry,
    WorkspaceIncludes,
};
use std::path::Path;

fn includes(text: &str) -> WorkspaceIncludes {
    let entry = PackageEntry::Loaded { path: "config.yaml".into(), text: text.to_string() };
    WorkspaceIncludes { package_entries: [(0, entry)].into(), ..WorkspaceIncludes::default() }
}

#[test]
fn an_installed_entry_applies_all_its_workspace_section_decides() {
    let none = WorkspaceIncludes::default();
    let policy = includes("workspace: {copyLocalDeps: never, addToRoot: warn}\n");
    let mut config = Config::default();
    apply_entries(&mut config, (&none, &policy), Path::new(".")).unwrap();
    assert!(!config.inject_workspace_packages);
    assert!(config.ignore_injected_markers);
    assert!(config.warn_on_add_to_workspace_root);

    let flat = includes("injectWorkspacePackages: false\nignoreWorkspaceRootCheck: false\n");
    apply_entries(&mut config, (&policy, &flat), Path::new(".")).unwrap();
    assert!(!config.ignore_injected_markers);
    assert!(!config.warn_on_add_to_workspace_root);
}

#[test]
fn a_command_line_setting_replaces_what_an_installed_entry_adds_to_it() {
    let none = WorkspaceIncludes::default();
    let policy = includes("workspace: {copyLocalDeps: always, addToRoot: warn}\n");
    let mut config = Config {
        cli_settings: ["injectWorkspacePackages", "ignoreWorkspaceRootCheck"]
            .map(str::to_string)
            .into(),
        ..Config::default()
    };
    apply_entries(&mut config, (&none, &policy), Path::new(".")).unwrap();
    assert!(!config.inject_workspace_packages);
    assert!(!config.ignore_injected_markers);
    assert!(!config.ignore_workspace_root_check);
    assert!(!config.warn_on_add_to_workspace_root);
}

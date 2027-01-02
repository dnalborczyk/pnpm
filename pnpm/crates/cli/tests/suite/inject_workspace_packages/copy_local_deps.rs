//! `workspace.copyLocalDeps` decides how every workspace dependency is
//! installed, so the `injected` markers of `dependenciesMeta` have no effect
//! next to it.

use crate::_utils::{
    WorkspaceFixture,
    read_manifest,
    write_manifest_value,
};
use serde_json::json;
use std::{
    fs,
    path::{
        Path,
        PathBuf,
    },
};

/// `app` marks its workspace dependency `lib` as injected.
struct MarkedFixture {
    workspace: WorkspaceFixture,
    base_settings: String,
    lib: PathBuf,
    app: PathBuf,
}

impl MarkedFixture {
    fn new() -> Self {
        let workspace = WorkspaceFixture::new();
        // Without this, a marked dependency with no peers stays a symlink.
        workspace.append_workspace_yaml("dedupeInjectedDeps: false\n");
        workspace.write_root_manifest("root", crate::_utils::ManifestDeps::default());
        let lib = workspace.project("lib", "lib", crate::_utils::ManifestDeps::default());
        let app = workspace.project("app", "app", crate::_utils::ManifestDeps::default());
        write_manifest_value(
            &app,
            &json!({
                "name": "app",
                "version": "1.0.0",
                "dependencies": { "lib": "workspace:*" },
                "dependenciesMeta": { "lib": { "injected": true } },
            }),
        );
        let base_settings = fs::read_to_string(manifest_path(&workspace)).unwrap();
        Self { workspace, base_settings, lib, app }
    }

    fn set_copy_local_deps(&self, value: Option<&str>) {
        let section = value
            .map(|value| format!("workspace:\n  copyLocalDeps: {value}\n"))
            .unwrap_or_default();
        fs::write(manifest_path(&self.workspace), format!("{}{section}", self.base_settings))
            .unwrap();
    }

    fn lib_is_linked(&self) -> bool {
        same_dir(&self.app.join("node_modules/lib"), &self.lib)
    }
}

fn manifest_path(workspace: &WorkspaceFixture) -> PathBuf {
    workspace.workspace.join("pnpm-workspace.yaml")
}

fn same_dir(left: &Path, right: &Path) -> bool {
    fs::canonicalize(left).unwrap() == fs::canonicalize(right).unwrap()
}

#[test]
fn changing_copy_local_deps_relinks_a_marked_dependency() {
    let fixture = MarkedFixture::new();
    for (value, linked) in [
        (None, false),
        (Some("never"), true),
        (Some("always"), false),
        (Some("never"), true),
        (Some("when-peers-differ"), true),
        (None, false),
    ] {
        fixture.set_copy_local_deps(value);
        fixture.workspace.run(["install"]);
        assert_eq!(fixture.lib_is_linked(), linked, "{value:?}");

        let lockfile = fixture.workspace.wanted();
        fixture.workspace.run(["install", "--frozen-lockfile"]);
        assert_eq!(fixture.workspace.wanted(), lockfile, "{value:?}");
        assert_eq!(fixture.lib_is_linked(), linked, "{value:?}");
    }
}

#[test]
fn add_keeps_an_ignored_marker_in_the_manifest() {
    let fixture = MarkedFixture::new();
    fixture.set_copy_local_deps(Some("never"));
    fixture.workspace.run_at(&fixture.app, ["add", "is-positive@1.0.0"]);
    let manifest = read_manifest(&fixture.app);
    assert_eq!(manifest["dependencies"]["is-positive"], "1.0.0");
    assert_eq!(manifest["dependenciesMeta"], json!({ "lib": { "injected": true } }));
    assert!(fixture.lib_is_linked());
}

#[test]
fn an_explicit_false_marker_keeps_the_lockfile_up_to_date() {
    let fixture = MarkedFixture::new();
    fixture.set_copy_local_deps(Some("never"));
    let mut manifest = read_manifest(&fixture.app);
    manifest["dependenciesMeta"]["lib"]["injected"] = json!(false);
    write_manifest_value(&fixture.app, &manifest);
    fixture.workspace.run(["install"]);
    fixture.workspace.run(["install", "--frozen-lockfile"]);
    assert!(fixture.lib_is_linked());
}

#[test]
fn a_legacy_deploy_copies_what_the_workspace_symlinks() {
    let fixture = MarkedFixture::new();
    fixture.set_copy_local_deps(Some("never"));
    fixture.workspace.run(["install"]);
    fixture.workspace.run(["--filter=app", "deploy", "--legacy", "deployed"]);
    let deployed = fixture.workspace.workspace.join("deployed");
    let deployed_lib = fs::canonicalize(deployed.join("node_modules/lib")).unwrap();
    assert!(deployed_lib.starts_with(fs::canonicalize(&deployed).unwrap()), "{deployed_lib:?}");
}

#[test]
fn a_deploy_from_the_shared_lockfile_accepts_ignored_markers() {
    for value in ["never", "when-peers-differ", "always"] {
        let fixture = MarkedFixture::new();
        fixture.workspace.project("nested", "nested", crate::_utils::ManifestDeps::default());
        write_manifest_value(
            &fixture.lib,
            &json!({
                "name": "lib",
                "version": "1.0.0",
                "dependencies": { "nested": "workspace:*" },
                "dependenciesMeta": { "nested": { "injected": true } },
            }),
        );
        fixture.set_copy_local_deps(Some(value));
        fixture.workspace.run(["install"]);
        fixture.workspace.run(["--filter=app", "deploy", "deployed"]);
        let deployed = fs::canonicalize(fixture.workspace.workspace.join("deployed")).unwrap();
        let lib = fs::canonicalize(deployed.join("node_modules/lib")).unwrap();
        assert!(lib.starts_with(&deployed), "{value}: {lib:?}");
        let nested = fs::canonicalize(lib.parent().unwrap().join("nested")).unwrap();
        assert!(nested.starts_with(&deployed), "{value}: {nested:?}");
    }
}

#[test]
fn an_unsaved_update_leaves_ignored_markers_out_of_the_lockfile() {
    let fixture = MarkedFixture::new();
    fixture.set_copy_local_deps(Some("never"));
    let mut manifest = read_manifest(&fixture.app);
    manifest["dependencies"]["is-positive"] = json!("^1.0.0");
    write_manifest_value(&fixture.app, &manifest);
    fixture.workspace.run(["install"]);
    fixture.workspace.run_at(&fixture.app, ["update", "--no-save"]);
    fixture.workspace.run(["install", "--frozen-lockfile"]);
}

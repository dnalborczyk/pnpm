use super::{
    init_section::insert_section_nulls,
    overlay,
    overlay_some,
    settings::WorkspaceSettings,
};
use crate::{
    Config,
    LinkWorkspacePackages,
};
use pnpm_workspace::WORKSPACE_FIELD_ALIASES;
use serde::{
    Deserialize,
    Serialize,
    de::{
        IntoDeserializer,
        MapAccess,
        Visitor,
        value::MapAccessDeserializer,
    },
};
use serde_json::{
    Map,
    Value,
};
use std::fmt;

/// The `workspace` section. Each field wins over its flat counterparts in
/// [`WORKSPACE_FIELD_ALIASES`].
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkspaceSectionSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_resolution: Option<LocalResolutionSetting>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cycles: Option<WorkspaceCyclesPolicy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub add_to_root: Option<AddToRootPolicy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copy_local_deps: Option<CopyLocalDeps>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sync_copied_deps_after_scripts: Option<Vec<String>>,
}

/// When a dependency declared with a plain version or range resolves to a
/// workspace package. A `workspace:` range always does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LocalResolution {
    Explicit,
    /// When the workspace version satisfies the range and is not lower than
    /// the version picked from the registry.
    Implicit,
    /// Whenever the workspace version satisfies the range.
    Prefer,
}

/// What a workspace dependency cycle does to an install or a recursive run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkspaceCyclesPolicy {
    Warn,
    Ignore,
    Error,
}

/// What `pnpm add` does in the workspace root without `--workspace-root`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AddToRootPolicy {
    Error,
    Warn,
    Allow,
}

/// Whether a workspace dependency is a copy of the project or a symlink to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CopyLocalDeps {
    Never,
    WhenPeersDiffer,
    Always,
}

/// The `workspace.localResolution` field: the mode alone, or an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum LocalResolutionSetting {
    Mode(LocalResolution),
    Options(LocalResolutionOptions),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalResolutionOptions {
    pub mode: LocalResolution,
    /// Apply `mode` to the dependencies of dependencies too.
    #[serde(default)]
    pub transitive: bool,
}

impl<'de> Deserialize<'de> for LocalResolutionSetting {
    fn deserialize<Deserializer>(deserializer: Deserializer) -> Result<Self, Deserializer::Error>
    where
        Deserializer: serde::Deserializer<'de>,
    {
        deserializer.deserialize_any(LocalResolutionVisitor)
    }
}

struct LocalResolutionVisitor;

impl<'de> Visitor<'de> for LocalResolutionVisitor {
    type Value = LocalResolutionSetting;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("explicit, implicit, prefer, or an object with a mode")
    }

    fn visit_str<Error>(self, value: &str) -> Result<Self::Value, Error>
    where
        Error: serde::de::Error,
    {
        LocalResolution::deserialize(value.into_deserializer()).map(LocalResolutionSetting::Mode)
    }

    fn visit_map<Access>(self, map: Access) -> Result<Self::Value, Access::Error>
    where
        Access: MapAccess<'de>,
    {
        let options = LocalResolutionOptions::deserialize(MapAccessDeserializer::new(map))?;
        match options.mode {
            LocalResolution::Explicit if options.transitive => Err(serde::de::Error::custom(
                "transitive: true needs mode: implicit or mode: prefer",
            )),
            LocalResolution::Explicit | LocalResolution::Implicit | LocalResolution::Prefer => {
                Ok(LocalResolutionSetting::Options(options))
            }
        }
    }
}

impl From<LocalResolutionSetting> for LocalResolutionOptions {
    fn from(setting: LocalResolutionSetting) -> Self {
        match setting {
            LocalResolutionSetting::Mode(mode) => Self { mode, transitive: false },
            LocalResolutionSetting::Options(options) => options,
        }
    }
}

impl LocalResolutionOptions {
    fn link_workspace_packages(self) -> LinkWorkspacePackages {
        match self.mode {
            LocalResolution::Explicit => LinkWorkspacePackages::Off,
            LocalResolution::Implicit | LocalResolution::Prefer if self.transitive => {
                LinkWorkspacePackages::Deep
            }
            LocalResolution::Implicit | LocalResolution::Prefer => {
                LinkWorkspacePackages::DirectOnly
            }
        }
    }

    fn prefer_workspace_packages(self) -> bool {
        match self.mode {
            LocalResolution::Explicit | LocalResolution::Implicit => false,
            LocalResolution::Prefer => true,
        }
    }
}

/// What the `workspace` section decides beyond its flat settings. It is kept
/// apart from the section, so that a flat setting dropped after the section
/// was flattened does not come back.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct WorkspaceSectionEffects {
    ignore_injected_markers: Option<bool>,
    warn_on_add_to_root: Option<bool>,
}

impl WorkspaceSectionEffects {
    /// The effects of a source that sets the flat settings `is_set` names
    /// without the section. Such a flat setting also replaces what the section
    /// of a lower source added to it.
    #[must_use]
    pub fn of_flat_settings(is_set: impl Fn(&str) -> bool) -> Self {
        Self {
            ignore_injected_markers: is_set("injectWorkspacePackages").then_some(false),
            warn_on_add_to_root: is_set("ignoreWorkspaceRootCheck").then_some(false),
        }
    }

    /// These effects over `lower`, the effects of another source.
    #[must_use]
    pub fn over(self, lower: Self) -> Self {
        Self {
            ignore_injected_markers: self.ignore_injected_markers.or(lower.ignore_injected_markers),
            warn_on_add_to_root: self.warn_on_add_to_root.or(lower.warn_on_add_to_root),
        }
    }

    /// These effects in place of `previous`. What only `previous` decided is
    /// turned off.
    #[must_use]
    pub fn replacing(self, previous: Self) -> Self {
        self.over(Self {
            ignore_injected_markers: previous.ignore_injected_markers.map(|_| false),
            warn_on_add_to_root: previous.warn_on_add_to_root.map(|_| false),
        })
    }

    pub fn apply_to(self, config: &mut Config) {
        overlay(&mut config.ignore_injected_markers, self.ignore_injected_markers);
        overlay(&mut config.warn_on_add_to_workspace_root, self.warn_on_add_to_root);
    }
}

impl WorkspaceSettings {
    pub(super) fn expand_workspace_section_delta(
        map: &mut Map<String, Value>,
    ) -> serde_json::Result<WorkspaceSectionEffects> {
        let Some(section) = map.remove("workspace") else {
            return Ok(WorkspaceSectionEffects::default());
        };
        insert_section_nulls(map, &section, &WORKSPACE_FIELD_ALIASES);
        let mut settings = Self { workspace: serde_json::from_value(section)?, ..Self::default() };
        settings.flatten_workspace_section();
        crate::insert_set_fields(map, &settings);
        Ok(settings.workspace_effects)
    }

    /// Move the section's fields to their flat settings, and what they say
    /// beyond those to [`WorkspaceSectionEffects`].
    pub(super) fn flatten_workspace_section(&mut self) {
        let Some(section) = self.workspace.take() else { return };
        if let Some(local_resolution) = section.local_resolution.map(LocalResolutionOptions::from) {
            self.link_workspace_packages = Some(local_resolution.link_workspace_packages());
            self.prefer_workspace_packages = Some(local_resolution.prefer_workspace_packages());
        }
        if let Some(cycles) = section.cycles {
            self.flatten_cycles(cycles);
        }
        if let Some(add_to_root) = section.add_to_root {
            self.flatten_add_to_root(add_to_root);
        }
        if let Some(copy_local_deps) = section.copy_local_deps {
            self.flatten_copy_local_deps(copy_local_deps);
        }
        overlay_some(
            &mut self.sync_injected_deps_after_scripts,
            section.sync_copied_deps_after_scripts,
        );
    }

    pub(super) fn take_workspace_effects(&mut self) -> WorkspaceSectionEffects {
        let of_flat_settings = WorkspaceSectionEffects {
            ignore_injected_markers: self.inject_workspace_packages.map(|_| false),
            warn_on_add_to_root: self.ignore_workspace_root_check.map(|_| false),
        };
        std::mem::take(&mut self.workspace_effects).over(of_flat_settings)
    }

    fn flatten_cycles(&mut self, cycles: WorkspaceCyclesPolicy) {
        let (ignore, disallow) = match cycles {
            WorkspaceCyclesPolicy::Warn => (false, false),
            WorkspaceCyclesPolicy::Ignore => (true, false),
            WorkspaceCyclesPolicy::Error => (false, true),
        };
        self.ignore_workspace_cycles = Some(ignore);
        self.disallow_workspace_cycles = Some(disallow);
    }

    fn flatten_add_to_root(&mut self, add_to_root: AddToRootPolicy) {
        let (ignore_check, warn) = match add_to_root {
            AddToRootPolicy::Error => (false, false),
            AddToRootPolicy::Warn => (false, true),
            AddToRootPolicy::Allow => (true, false),
        };
        self.ignore_workspace_root_check = Some(ignore_check);
        self.workspace_effects.warn_on_add_to_root = Some(warn);
    }

    fn flatten_copy_local_deps(&mut self, copy_local_deps: CopyLocalDeps) {
        let (inject, dedupe) = match copy_local_deps {
            CopyLocalDeps::Never => (false, true),
            CopyLocalDeps::WhenPeersDiffer => (true, true),
            CopyLocalDeps::Always => (true, false),
        };
        self.inject_workspace_packages = Some(inject);
        self.dedupe_injected_deps = Some(dedupe);
        self.workspace_effects.ignore_injected_markers = Some(true);
    }
}

impl WorkspaceSectionSettings {
    /// The section as `config` resolved it, whichever spelling set a field.
    #[must_use]
    pub fn from_resolved(config: &Config) -> Self {
        Self {
            local_resolution: Some(resolved_local_resolution(config)),
            cycles: Some(if config.ignore_workspace_cycles {
                WorkspaceCyclesPolicy::Ignore
            } else if config.disallow_workspace_cycles {
                WorkspaceCyclesPolicy::Error
            } else {
                WorkspaceCyclesPolicy::Warn
            }),
            add_to_root: Some(if config.ignore_workspace_root_check {
                AddToRootPolicy::Allow
            } else if config.warn_on_add_to_workspace_root {
                AddToRootPolicy::Warn
            } else {
                AddToRootPolicy::Error
            }),
            copy_local_deps: resolved_copy_local_deps(config),
            sync_copied_deps_after_scripts: Some(config.sync_injected_deps_after_scripts.clone()),
        }
    }
}

/// `None` when `injected` markers still decide for some dependencies, which no
/// value of the field expresses.
fn resolved_copy_local_deps(config: &Config) -> Option<CopyLocalDeps> {
    if config.inject_workspace_packages {
        return Some(if config.dedupe_injected_deps {
            CopyLocalDeps::WhenPeersDiffer
        } else {
            CopyLocalDeps::Always
        });
    }
    config.ignore_injected_markers.then_some(CopyLocalDeps::Never)
}

fn resolved_local_resolution(config: &Config) -> LocalResolutionSetting {
    let mode = if config.prefer_workspace_packages {
        LocalResolution::Prefer
    } else {
        LocalResolution::Implicit
    };
    match config.link_workspace_packages {
        LinkWorkspacePackages::Off => LocalResolutionSetting::Mode(LocalResolution::Explicit),
        LinkWorkspacePackages::DirectOnly => LocalResolutionSetting::Mode(mode),
        LinkWorkspacePackages::Deep => {
            LocalResolutionSetting::Options(LocalResolutionOptions { mode, transitive: true })
        }
    }
}

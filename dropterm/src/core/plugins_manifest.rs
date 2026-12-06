//! The plugin manifest contract (plugin-manifest spec): the dir
//! layout's scan, the `plugin.json` v1 vocabulary, the activation
//! resolution, and the `plugins-settings.json` store. Pure data and
//! validation — no gpui, no mlua — the slot-contract discipline: the
//! host (`lua_host`) consumes the activation set, the shell
//! (`app_shell`) the advertising rows, and the settings window the
//! declared rows, all from one module so the dual scans cannot drift.
//!
//! Every observable step is a log line in the house shape: the scan
//! returns the lines' bodies (the caller prefixes the
//! `dropterm: plugins:` namespace) so tests pin the exact text and
//! the owner reviews the shapes (checkpoint PM-B). Closed
//! vocabularies fail-to-default — one bad row costs its row, one bad
//! manifest costs its plugin, never a sibling.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::keybinds::{MAX_COMMAND_NAME_LEN, valid_command_name};
use crate::core::profile::{Profile, command_line_parts};
use crate::core::settings::{ProfileSavePlan, plan_profile_offer, profile_named};
use crate::core::theme_files::UserScheme;

/// The script file every plugin dir carries (`plugins/<id>/plugin.lua`).
pub const SCRIPT_FILE_NAME: &str = "plugin.lua";

/// The optional manifest file (`plugins/<id>/plugin.json`); its
/// absence is today's eager behavior plus a nudge line.
pub const MANIFEST_FILE_NAME: &str = "plugin.json";

/// The tab strip's band id (panel-bands spec): the shell's own, so a
/// manifest band may not take it.
pub const SHELL_BAND_ID: &str = "tab-strip";

/// The core chips plugin's id (panel-bands spec): the embedded plugin
/// that fills the band `chips`. A user plugin dir with the same id
/// shadows it whole.
pub const CORE_CHIPS_ID: &str = "core-chips";

/// The core links plugin's id (clickable-text spec): the embedded
/// plugin that answers the `link-open` chain last. A user plugin dir
/// with the same id shadows it whole.
pub const CORE_LINKS_ID: &str = "core-links";

/// The band the core chips fill (panel-bands ruling 32): the embedded
/// manifest declares it, and the `Ctrl+Shift+B` chord's arm and the
/// palette's row name it.
pub const CHIPS_BAND_ID: &str = "chips";

/// The core labels plugin's id (tab-labels spec): the embedded plugin
/// that paints each tab's label through `tab_chips` and owns the
/// "Label…" door on the tab menu. A user plugin dir with the same id
/// shadows it whole.
pub const CORE_LABELS_ID: &str = "core-labels";

/// One plugin shipped inside the binary (panel-bands spec). Its
/// manifest and its script are text in the binary, never files on the
/// user's disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbeddedPlugin {
    pub id: &'static str,
    pub manifest: &'static str,
    pub script: &'static str,
}

/// The plugins the binary ships inside itself (panel-bands spec): the
/// core chips, then the core labels (tab-labels), then the links floor
/// — the list's own order, the link-open chain's last seat reading it
/// (clickable-text spec).
pub fn core_plugins() -> &'static [EmbeddedPlugin] {
    &[
        EmbeddedPlugin {
            id: CORE_CHIPS_ID,
            manifest: include_str!("plugins/core-chips/plugin.json"),
            script: include_str!("plugins/core-chips/plugin.lua"),
        },
        EmbeddedPlugin {
            id: CORE_LABELS_ID,
            manifest: include_str!("plugins/core-labels/plugin.json"),
            script: include_str!("plugins/core-labels/plugin.lua"),
        },
        EmbeddedPlugin {
            id: CORE_LINKS_ID,
            manifest: include_str!("plugins/core-links/plugin.json"),
            script: include_str!("plugins/core-links/plugin.lua"),
        },
    ]
}

/// The settings store's file name, under the config dir — the same
/// dir `plugins/` lives in. User config: the settings window is its
/// only writer, scripts never touch it.
pub const STORE_FILE_NAME: &str = "plugins-settings.json";

/// The state store's file name, under the config dir — the same dir
/// `plugins/` and `plugins-settings.json` live in. Script-owned
/// state: the host thread is its only writer.
pub const STATE_FILE_NAME: &str = "plugins-state.json";

/// One command a manifest declares, before any interpreter exists:
/// the slug (the same charset the runtime port enforces, gated by
/// [`valid_command_name`]) and the description shown in rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredCommand {
    pub id: String,
    pub description: String,
}

impl DeclaredCommand {
    /// The derived activation event: declared commands implicitly
    /// carry `on_command:<id>` (VS Code's rule) — a lazy plugin loads
    /// on its first declared-command dispatch.
    pub fn activation_event(&self) -> String {
        format!("on_command:{}", self.id)
    }
}

/// The six declared setting types (the full VS Code set), the row's
/// default riding its variant so a kind and its default cannot
/// disagree. A manifest default of the wrong type for its row costs
/// one log line and falls to the builtin default.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingKind {
    Boolean {
        default: bool,
    },
    String {
        default: String,
    },
    Number {
        default: f64,
    },
    Enum {
        values: Vec<String>,
        default: String,
    },
    Array {
        default: Vec<serde_json::Value>,
    },
    Object {
        default: serde_json::Map<String, serde_json::Value>,
    },
}

impl SettingKind {
    /// The row's default as a JSON value — the ctx carry's fallback
    /// (PM4) and the store merge's floor, whatever the manifest
    /// declared or the builtin stood in for.
    pub fn default_value(&self) -> serde_json::Value {
        match self {
            SettingKind::Boolean { default } => serde_json::Value::Bool(*default),
            SettingKind::String { default } | SettingKind::Enum { default, .. } => {
                serde_json::Value::String(default.clone())
            }
            SettingKind::Number { default } => serde_json::json!(default),
            SettingKind::Array { default } => serde_json::Value::Array(default.clone()),
            SettingKind::Object { default } => serde_json::Value::Object(default.clone()),
        }
    }

    /// The builtin default for this kind — the fail-to-default floor
    /// (`false`, `""`, `0`, the first enum value, `[]`, `{}`).
    fn builtin(&self) -> Self {
        match self {
            SettingKind::Boolean { .. } => SettingKind::Boolean { default: false },
            SettingKind::String { .. } => SettingKind::String {
                default: String::new(),
            },
            SettingKind::Number { .. } => SettingKind::Number { default: 0.0 },
            SettingKind::Enum { values, .. } => SettingKind::Enum {
                values: values.clone(),
                default: values.first().cloned().unwrap_or_default(),
            },
            SettingKind::Array { .. } => SettingKind::Array {
                default: Vec::new(),
            },
            SettingKind::Object { .. } => SettingKind::Object {
                default: serde_json::Map::new(),
            },
        }
    }
}

/// One settings row a manifest declares: the key (unique per plugin,
/// the store's and `ctx.settings`' field name), the display label,
/// the typed kind with its default, and the optional description.
#[derive(Debug, Clone, PartialEq)]
pub struct DeclaredSetting {
    pub key: String,
    pub label: String,
    pub kind: SettingKind,
    pub description: Option<String>,
}

/// How a plugin's script joins the interpreter (SPEC-plugin-manifest's
/// ruling): derived `on_command:<id>` only — load on first dispatch;
/// `on_startup` — load at host start; `on_startup_finished` — defer
/// past the 50 ms first-painted-frame window. A dir without a
/// manifest resolves to [`Activation::AtStartup`] (today's eager
/// behavior); a manifest resolving both explicit tokens takes the
/// strongest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Activation {
    #[default]
    Lazy,
    AtStartup,
    AfterStartup,
}

/// One permission a manifest declares (clipboard-signal spec): a
/// closed vocabulary, one slug per arm. A permission is a declaration
/// the user sees on the plugin's card, not a boundary: scripts have
/// the full standard library and there is no sandbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    /// Receive the `clipboard-change` event.
    ClipboardWatch,
    /// Receive the `link-hover` event (clickable-text spec, link-hooks
    /// Task 1): watch which link the pointer is over.
    LinkWatch,
}

impl Permission {
    /// The slug the manifest declares.
    pub fn slug(&self) -> &'static str {
        match self {
            Self::ClipboardWatch => "clipboard-watch",
            Self::LinkWatch => "link-watch",
        }
    }

    /// The line the Plugins page shows for it.
    pub fn line(&self) -> &'static str {
        match self {
            Self::ClipboardWatch => "Can watch the clipboard",
            Self::LinkWatch => "Can watch the links you point at",
        }
    }
}

/// The permission a manifest's slug names, or `None` for a word the
/// vocabulary does not know: the vocabulary's one door.
pub fn permission_of(slug: &str) -> Option<Permission> {
    match slug {
        "clipboard-watch" => Some(Permission::ClipboardWatch),
        "link-watch" => Some(Permission::LinkWatch),
        _ => None,
    }
}

/// One scanned plugin: the dir name is the persistent key (log lines,
/// settings grouping, later modules' storage keys); the manifest
/// `"name"` overrides display only. `has_manifest` distinguishes the
/// nudge case; `has_script` lets the host skip an empty dir without
/// a confusing load line.
#[derive(Debug, Clone, PartialEq)]
pub struct ScannedPlugin {
    pub id: String,
    pub display_name: Option<String>,
    pub has_script: bool,
    pub has_manifest: bool,
    pub activation: Activation,
    pub commands: Vec<DeclaredCommand>,
    pub settings: Vec<DeclaredSetting>,
    /// The manifest's `styles` rules (style-engine SE3), origin
    /// attached — chrome restyles from launch, no interpreter.
    pub styles: Vec<crate::core::style_engine::Rule>,
    /// The manifest's `profiles` (profile-contrib PR1): what the
    /// plugin offers the user, in declaration order.
    pub profiles: Vec<DeclaredProfile>,
    /// The manifest's `bands` (panel-bands spec): the bands the plugin
    /// declares, in declaration order. Two plugins declaring one band
    /// id is the band set's merge, never the scan's.
    pub bands: Vec<DeclaredBand>,
    /// The manifest's `panels` (panel-float spec): the Panels the
    /// plugin declares, in declaration order. Two plugins declaring
    /// one Panel id share one Panel: the merge is the Panel registry's
    /// (the shell's), never the scan's.
    pub panels: Vec<DeclaredPanel>,
    /// The manifest's `menu` (context-menu-rows spec): the rows the
    /// plugin puts in the terminal's context menu, in declaration
    /// order. Which of them show, and in what order, is the user's
    /// list, judged when the menu opens.
    pub menu: Vec<DeclaredMenuRow>,
    /// The manifest's `tab-menu` (plugin-tab-menu spec): the rows the
    /// plugin puts on a tab's own right-click menu, in declaration
    /// order. A row shows on every tab in v1; a profile's plugin scope
    /// filters the rows a tab's menu holds.
    pub tab_menu: Vec<DeclaredTabMenuRow>,
    /// The manifest's `permissions` (clipboard-signal spec): what the
    /// plugin asks to be told, in declaration order.
    pub permissions: Vec<Permission>,
    /// The script is the binary's own (panel-bands spec): an embedded
    /// plugin, whose text is read from memory where a dir plugin's is
    /// read from its file.
    pub embedded: bool,
}

/// One band a manifest declares (panel-bands spec): the slug that
/// names it, and the column edge it docks to.
#[derive(Debug, Clone, PartialEq)]
pub struct DeclaredBand {
    pub id: String,
    pub edge: DeclaredEdge,
}

/// The edge a band is put at (panel-bands spec): one of the drawer
/// column's two, or `free`, the edge opposite the drawer's anchor,
/// resolved when the band set lays. A manifest declares it, and the
/// state file remembers it in the same words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeclaredEdge {
    Top,
    Bottom,
    Free,
}

/// What one summon of a Panel does (panel-float spec): flash its
/// members where they stand in the rail, or pop the Panel out as a
/// floating window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummonAct {
    Reveal,
    Float,
}

/// One Panel a manifest declares (panel-float spec): the slug that
/// names it, the title its window and its palette row show, and what
/// one summon does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredPanel {
    pub id: String,
    pub title: String,
    pub on_summon: SummonAct,
}

/// When a menu row shows (context-menu-rows spec): always, only with a
/// selection, or only with a word under the click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuWhen {
    Always,
    Selection,
    Word,
}

/// One menu row a manifest declares (context-menu-rows spec), before
/// any interpreter exists: the label the menu shows, the declared
/// command a pick runs, and when the row shows. The user's
/// `context_menu_rows` list addresses it as `plugin-id/command-id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredMenuRow {
    pub label: String,
    pub command: String,
    pub condition: MenuWhen,
}

/// One tab-menu row a manifest declares (plugin-tab-menu spec), before
/// any interpreter exists: the label the row shows and the declared
/// command a pick runs on the clicked tab. The row carries no
/// condition: it shows on every tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredTabMenuRow {
    pub label: String,
    pub command: String,
}

/// One profile a manifest offers the user (profile-contrib PR1): the
/// slug that names the declaration on the Plugins page, and the
/// profile it would add, carried verbatim. An offer, never a profile:
/// nothing runs until the user adds it on that page.
#[derive(Debug, Clone, PartialEq)]
pub struct DeclaredProfile {
    pub id: String,
    pub profile: Profile,
}

/// One scan's result: the registry in dir-name order and the log-line
/// bodies, in emission order. Pure — the caller emits.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PluginScan {
    pub plugins: Vec<ScannedPlugin>,
    pub logs: Vec<String>,
}

/// The manifest-derived half of one plugin, [`parse_manifest`]'s
/// output.
#[derive(Debug, Clone, PartialEq)]
struct ManifestData {
    display_name: Option<String>,
    commands: Vec<DeclaredCommand>,
    settings: Vec<DeclaredSetting>,
    styles: Vec<crate::core::style_engine::Rule>,
    profiles: Vec<DeclaredProfile>,
    bands: Vec<DeclaredBand>,
    panels: Vec<DeclaredPanel>,
    menu: Vec<DeclaredMenuRow>,
    tab_menu: Vec<DeclaredTabMenuRow>,
    permissions: Vec<Permission>,
    activation: Activation,
}

/// Walk `dir` one level: loose `.lua` files and non-slug dirs collect
/// a loud-skip line each (the ruled hard break), dirs parse
/// `plugin.json`, deeper nesting is ignored, and non-dir non-lua
/// entries stay silent (today's behavior for a stray README). A
/// missing dir is the silent first run; another read error is one
/// line and an empty scan. Order is dir-name order, the deterministic
/// registration order today's loader also sorts by.
///
/// # Errors
///
/// None panic: every failure is a log line in the result, never a
/// raise.
pub fn scan(dir: &Path) -> PluginScan {
    let mut names: Vec<(String, PathBuf, bool)> = match fs::read_dir(dir) {
        Ok(entries) => entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let name = path.file_name()?.to_string_lossy().into_owned();
                Some((name, path.clone(), path.is_dir()))
            })
            .collect(),
        Err(err) if err.kind() == io::ErrorKind::NotFound => return PluginScan::default(),
        Err(err) => {
            return PluginScan {
                plugins: Vec::new(),
                logs: vec![format!("cannot read {}: {err}", dir.display())],
            };
        }
    };
    names.sort_by(|a, b| a.0.cmp(&b.0));

    let mut scan = PluginScan::default();
    for (name, path, is_dir) in names {
        if !is_dir {
            if path.extension().is_some_and(|ext| ext == "lua") {
                scan.logs.push(format!(
                    "skipped loose {name}: plugins are plugin dirs now \
                     (plugins/<id>/{SCRIPT_FILE_NAME}); see docs/docs/plugins.md"
                ));
            }
            continue;
        }
        if !valid_command_name(&name) {
            scan.logs.push(format!(
                "skipped {name}: not a plugin id (lowercase letters, digits, hyphens, \
                 up to {MAX_COMMAND_NAME_LEN} characters); see docs/docs/plugins.md"
            ));
            continue;
        }

        let has_script = path.join(SCRIPT_FILE_NAME).is_file();
        let bytes = match fs::read_to_string(path.join(MANIFEST_FILE_NAME)) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                scan.logs.push(format!(
                    "{name}: no plugin.json manifest; loading eager (see docs/docs/plugins.md)"
                ));
                scan.plugins.push(ScannedPlugin {
                    id: name,
                    display_name: None,
                    has_script,
                    has_manifest: false,
                    activation: Activation::AtStartup,
                    commands: Vec::new(),
                    settings: Vec::new(),
                    styles: Vec::new(),
                    profiles: Vec::new(),
                    bands: Vec::new(),
                    panels: Vec::new(),
                    menu: Vec::new(),
                    tab_menu: Vec::new(),
                    permissions: Vec::new(),
                    embedded: false,
                });
                continue;
            }
            Err(err) => {
                scan.logs
                    .push(format!("skipped {name}: plugin.json unreadable: {err}"));
                continue;
            }
        };

        let (data, logs) = parse_manifest(&name, &bytes);
        scan.logs.extend(logs);
        if let Some(data) = data {
            scan.plugins.push(ScannedPlugin {
                id: name,
                display_name: data.display_name,
                has_script,
                has_manifest: true,
                activation: data.activation,
                commands: data.commands,
                settings: data.settings,
                styles: data.styles,
                profiles: data.profiles,
                bands: data.bands,
                panels: data.panels,
                menu: data.menu,
                tab_menu: data.tab_menu,
                permissions: data.permissions,
                embedded: false,
            });
        }
    }
    scan
}

/// Put the embedded plugins in front of a scan (panel-bands spec):
/// each first, in the list's order, so each loads before every dir
/// plugin and a view of its own yields its seat only to a later
/// registration. A scan that already holds an embedded plugin's id is
/// a user dir with that id: it shadows the embedded plugin whole, at
/// one line. The scan of a missing dir is empty; this is what makes
/// the core plugin stand.
pub fn merge_embedded(scan: &mut PluginScan, embedded: &[EmbeddedPlugin]) {
    let mut front: Vec<ScannedPlugin> = Vec::new();
    for plugin in embedded {
        if scan.plugins.iter().any(|user| user.id == plugin.id) {
            scan.logs.push(format!(
                "{}: shadowed whole by the user's plugin dir with its id",
                plugin.id
            ));
            continue;
        }
        let (data, logs) = parse_manifest(plugin.id, plugin.manifest);
        scan.logs.extend(logs);
        if let Some(data) = data {
            front.push(ScannedPlugin {
                id: plugin.id.to_owned(),
                display_name: data.display_name,
                has_script: true,
                has_manifest: true,
                activation: data.activation,
                commands: data.commands,
                settings: data.settings,
                styles: data.styles,
                profiles: data.profiles,
                bands: data.bands,
                panels: data.panels,
                menu: data.menu,
                tab_menu: data.tab_menu,
                permissions: data.permissions,
                embedded: true,
            });
        }
    }
    let mut plugins = front;
    plugins.append(&mut scan.plugins);
    scan.plugins = plugins;
}

/// The v1 manifest's serde shape — kebab-case keys, closed
/// vocabulary: unknown keys flatten into a map the parse logs and
/// ignores; a structurally wrong manifest (a non-array `commands`, a
/// non-string `name`) fails the parse and skips the plugin.
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct RawManifest {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    commands: Vec<RawCommand>,
    #[serde(default)]
    settings: Vec<RawSetting>,
    #[serde(default)]
    profiles: Vec<RawProfile>,
    /// Raw on purpose: a `bands` that is not an array costs one line
    /// and the plugin's other keys stand, where a typed list would
    /// fail the manifest's whole parse.
    #[serde(default)]
    bands: serde_json::Value,
    /// Raw on purpose, the `bands` rule: a `panels` that is not an
    /// array costs one line and the plugin's other keys stand, where
    /// a typed list would fail the manifest's whole parse.
    #[serde(default)]
    panels: serde_json::Value,
    /// Typed like `commands` (context-menu-rows spec): a `menu` that
    /// is not an array, or an entry that is not an object, fails the
    /// parse and skips the plugin, as a structural fault of any key
    /// does. Only a wrong-typed field inside an entry costs its row.
    #[serde(default)]
    menu: Vec<RawMenuRow>,
    /// Typed like `menu` (plugin-tab-menu spec): a `tab-menu` that is
    /// not an array, or an entry that is not an object, fails the
    /// parse and skips the plugin, as a structural fault of any key
    /// does. Only a wrong-typed field inside an entry costs its row.
    #[serde(default)]
    tab_menu: Vec<RawTabMenuRow>,
    /// An array of anything (clipboard-signal spec): a wrong entry
    /// costs the entry and never the plugin, where a typed list would
    /// fail the manifest's whole parse. A `permissions` that is not an
    /// array is a structural fault of the key, and skips the plugin.
    #[serde(default)]
    permissions: Vec<serde_json::Value>,
    #[serde(default)]
    styles: Vec<RawStyleRule>,
    #[serde(default)]
    activation: Vec<String>,
    #[serde(flatten)]
    unknown: BTreeMap<String, serde_json::Value>,
}

/// One `profiles` entry's serde shape (profile-contrib PR1),
/// kebab-case as everywhere in the manifest. Every field arrives as
/// raw JSON on purpose: a wrong-typed field is a fault of its own row,
/// where a typed field here would fail serde's parse and cost the
/// whole manifest. [`build_profile`] reads each type by hand, so its
/// line can name the key.
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct RawProfile {
    #[serde(default)]
    id: serde_json::Value,
    #[serde(default)]
    name: serde_json::Value,
    #[serde(default)]
    command: serde_json::Value,
    #[serde(default)]
    cwd: serde_json::Value,
    #[serde(default)]
    env: serde_json::Value,
    #[serde(default)]
    color_scheme: serde_json::Value,
    #[serde(default)]
    font_size: serde_json::Value,
    #[serde(default)]
    scrollback_lines: serde_json::Value,
    #[serde(flatten)]
    unknown: BTreeMap<String, serde_json::Value>,
}

/// One `bands` entry's serde shape (panel-bands spec), the
/// [`RawProfile`] rule: every field arrives as raw JSON, so a
/// wrong-typed field is a fault of its own row and its line can name
/// the key. [`build_band`] reads each type by hand.
#[derive(Deserialize)]
struct RawBand {
    #[serde(default)]
    id: serde_json::Value,
    #[serde(default)]
    edge: serde_json::Value,
    #[serde(flatten)]
    unknown: BTreeMap<String, serde_json::Value>,
}

/// One `panels` entry's serde shape (panel-float spec), the
/// [`RawBand`] rule: every field arrives as raw JSON, so a
/// wrong-typed field is a fault of its own row and its line can name
/// the key. [`build_panel`] reads each type by hand. The act's key is
/// `on_summon`, as the spec writes it, so this shape carries no
/// `rename_all`.
#[derive(Deserialize)]
struct RawPanel {
    #[serde(default)]
    id: serde_json::Value,
    #[serde(default)]
    title: serde_json::Value,
    #[serde(default)]
    on_summon: serde_json::Value,
    #[serde(flatten)]
    unknown: BTreeMap<String, serde_json::Value>,
}

/// One `menu` entry's serde shape (context-menu-rows spec), the
/// [`RawProfile`] rule: every field arrives as raw JSON, so a
/// wrong-typed field is a fault of its own row and its line can name
/// the key. [`build_menu_row`] reads each type by hand.
#[derive(Deserialize)]
struct RawMenuRow {
    #[serde(default)]
    label: serde_json::Value,
    #[serde(default)]
    command: serde_json::Value,
    #[serde(default, rename = "when")]
    condition: serde_json::Value,
    #[serde(flatten)]
    unknown: BTreeMap<String, serde_json::Value>,
}

/// One `tab-menu` entry's serde shape (plugin-tab-menu spec), the
/// [`RawProfile`] rule: every field arrives as raw JSON, so a
/// wrong-typed field is a fault of its own row and its line can name
/// the key. [`build_tab_menu_row`] reads each type by hand. A `when`
/// is no field here: the row refuses it, and a field would make it a
/// key of the vocabulary's group.
#[derive(Deserialize)]
struct RawTabMenuRow {
    #[serde(default)]
    label: serde_json::Value,
    #[serde(default)]
    command: serde_json::Value,
    #[serde(flatten)]
    unknown: BTreeMap<String, serde_json::Value>,
}

/// One `styles` rule object's serde form (style-engine SE3): the
/// closed `{selector, declarations}` shape, kebab-case as everywhere
/// in the manifest; unknown keys flatten and warn-and-ignore.
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct RawStyleRule {
    #[serde(default)]
    selector: Option<String>,
    #[serde(default)]
    declarations: Option<serde_json::Value>,
    #[serde(flatten)]
    unknown: BTreeMap<String, serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct RawCommand {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(flatten)]
    unknown: BTreeMap<String, serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct RawSetting {
    #[serde(default)]
    key: Option<String>,
    #[serde(default, rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    default: Option<serde_json::Value>,
    #[serde(default, rename = "enum")]
    enum_values: Option<Vec<String>>,
    #[serde(default)]
    description: Option<String>,
    #[serde(flatten)]
    unknown: BTreeMap<String, serde_json::Value>,
}

/// Parse one manifest's bytes: the plugin id names the log lines.
/// Returns the manifest data — or `None` when the manifest is
/// unusable (unreadable shape), always with the exact log bodies.
fn parse_manifest(id: &str, bytes: &str) -> (Option<ManifestData>, Vec<String>) {
    let raw: RawManifest = match serde_json::from_str(bytes) {
        Ok(raw) => raw,
        Err(err) => {
            return (None, vec![format!("skipped {id}: plugin.json: {err}")]);
        }
    };

    let mut logs = Vec::new();
    for key in raw.unknown.keys() {
        // The editor's pointer to the manifest's shape: no contract
        // row names it, and every manifest may carry it.
        if key == "$schema" {
            continue;
        }
        logs.push(format!("{id}: ignoring unknown manifest key '{key}'"));
    }

    let mut commands = Vec::new();
    let mut command_ids: Vec<String> = Vec::new();
    for raw_command in raw.commands {
        for key in raw_command.unknown.keys() {
            logs.push(format!("{id}: ignoring unknown command key '{key}'"));
        }
        let Some(command_id) = raw_command.id else {
            logs.push(format!(
                "{id}: a manifest command is missing its 'id'; skipping the command"
            ));
            continue;
        };
        if !valid_command_name(&command_id) {
            logs.push(format!(
                "{id}: manifest command '{command_id}' would not register: names are \
                 lowercase slugs (letters, digits, hyphens) up to \
                 {MAX_COMMAND_NAME_LEN} characters"
            ));
            continue;
        }
        let Some(description) = raw_command.description else {
            logs.push(format!(
                "{id}: manifest command '{command_id}' is missing its 'description'; \
                 skipping the command"
            ));
            continue;
        };
        if command_ids.contains(&command_id) {
            logs.push(format!(
                "{id}: manifest command '{command_id}' declared twice; keeping the first"
            ));
            continue;
        }
        command_ids.push(command_id.clone());
        commands.push(DeclaredCommand {
            id: command_id,
            description,
        });
    }

    let mut settings = Vec::new();
    let mut setting_keys: Vec<String> = Vec::new();
    for raw_setting in raw.settings {
        for key in raw_setting.unknown.keys() {
            logs.push(format!("{id}: ignoring unknown setting key '{key}'"));
        }
        let Some(key) = raw_setting.key else {
            logs.push(format!(
                "{id}: a settings row is missing its 'key'; skipping the row"
            ));
            continue;
        };
        if setting_keys.contains(&key) {
            logs.push(format!(
                "{id}: setting '{key}' declared twice; keeping the first"
            ));
            continue;
        }
        let Some(kind_word) = raw_setting.kind else {
            logs.push(format!(
                "{id}: setting '{key}' is missing its 'type'; skipping the row"
            ));
            continue;
        };
        let Some(label) = raw_setting.label else {
            logs.push(format!(
                "{id}: setting '{key}' is missing its 'label'; skipping the row"
            ));
            continue;
        };
        let Some(kind) = build_setting_kind(&kind_word, raw_setting.enum_values.as_deref()) else {
            if kind_word == "enum" {
                logs.push(format!(
                    "{id}: setting '{key}' needs a non-empty 'enum' list; \
                     skipping the row"
                ));
            } else {
                logs.push(format!(
                    "{id}: setting '{key}' has an unknown type '{kind_word}'; \
                     skipping the row"
                ));
            }
            continue;
        };
        let kind = match &raw_setting.default {
            None => kind.builtin(),
            Some(value) if value_matches_kind(&kind, value) => with_default(&kind, value),
            Some(_) => {
                logs.push(format!(
                    "{id}: setting '{key}' default is the wrong type; \
                     using the builtin default"
                ));
                kind.builtin()
            }
        };
        setting_keys.push(key.clone());
        settings.push(DeclaredSetting {
            key,
            label,
            kind,
            description: raw_setting.description,
        });
    }

    let (profiles, profile_logs) = declared_profiles(id, raw.profiles);
    logs.extend(profile_logs);

    let (bands, band_logs) = declared_bands(id, raw.bands);
    logs.extend(band_logs);

    let (panels, panel_logs) = declared_panels(id, raw.panels);
    logs.extend(panel_logs);

    let (menu, menu_logs) = declared_menu(id, raw.menu, &commands);
    logs.extend(menu_logs);

    let (tab_menu, tab_menu_logs) = declared_tab_menu(id, raw.tab_menu, &commands);
    logs.extend(tab_menu_logs);

    let (permissions, permission_logs) = declared_permissions(id, raw.permissions);
    logs.extend(permission_logs);

    // The manifest's styles (style-engine SE3): each rule object
    // parses by the engine's shared rule parse — a rule object
    // outside the vocabulary, an empty selector or declarations, or
    // an unparseable selector drops the rule with one line; chrome
    // restyles from launch, no interpreter.
    let mut styles = Vec::new();
    for raw_rule in raw.styles {
        for key in raw_rule.unknown.keys() {
            logs.push(format!("{id}: ignoring unknown style-rule key '{key}'"));
        }
        let mut rule_logs = Vec::new();
        let value = serde_json::json!({
            "selector": raw_rule.selector,
            "declarations": raw_rule.declarations,
        });
        let parsed = crate::core::style_engine::parse_rule_object(&value, &mut rule_logs);
        for line in rule_logs {
            logs.push(format!("{id}: {line}"));
        }
        if let Some((selector, declarations)) = parsed {
            styles.push(crate::core::style_engine::Rule {
                origin: crate::core::style_engine::RuleOrigin::Manifest {
                    plugin: id.to_owned(),
                },
                selector,
                declarations,
            });
        }
    }

    let mut activation = Activation::Lazy;
    for token in raw.activation {
        match token.as_str() {
            "on_startup" => activation = Activation::AtStartup,
            "on_startup_finished" => {
                if activation == Activation::Lazy {
                    activation = Activation::AfterStartup;
                }
            }
            other => logs.push(format!("{id}: ignoring unknown activation '{other}'")),
        }
    }

    (
        Some(ManifestData {
            display_name: raw.name,
            commands,
            settings,
            styles,
            profiles,
            bands,
            panels,
            menu,
            tab_menu,
            permissions,
            activation,
        }),
        logs,
    )
}

/// The `profiles` array's scan (profile-contrib PR1): one row in, one
/// declared profile out — or one line, the first fault the row
/// carries. A duplicate id keeps the first row that stood. The rules
/// are structural only: the key shapes, and the slug and command-line
/// rules the rest of the manifest already applies. What depends on
/// live state — a free name, the font band, the scheme registry, the
/// env keys — is the profile form's planner's, and nothing here
/// repeats it.
fn declared_profiles(
    plugin_id: &str,
    raw_profiles: Vec<RawProfile>,
) -> (Vec<DeclaredProfile>, Vec<String>) {
    let mut logs = Vec::new();
    let mut profiles: Vec<DeclaredProfile> = Vec::new();
    for raw in raw_profiles {
        for key in raw.unknown.keys() {
            logs.push(format!("{plugin_id}: ignoring unknown profile key '{key}'"));
        }
        let declared = match build_profile(plugin_id, raw) {
            Ok(declared) => declared,
            Err(line) => {
                logs.push(line);
                continue;
            }
        };
        if profiles.iter().any(|kept| kept.id == declared.id) {
            logs.push(format!(
                "{plugin_id}: profile '{}' declared twice; keeping the first",
                declared.id
            ));
            continue;
        }
        profiles.push(declared);
    }
    (profiles, logs)
}

/// The `bands` key's scan (panel-bands spec): one row in, one
/// declared band out, or one line, the first fault the row carries. A
/// duplicate id keeps the first row that stood. The edge's `free` is
/// kept as declared: which edge it is depends on the anchor, and is
/// the band set's to resolve.
fn declared_bands(
    plugin_id: &str,
    raw_bands: serde_json::Value,
) -> (Vec<DeclaredBand>, Vec<String>) {
    let rows = match raw_bands {
        serde_json::Value::Null => Vec::new(),
        serde_json::Value::Array(rows) => rows,
        _ => {
            return (
                Vec::new(),
                vec![format!(
                    "{plugin_id}: ignoring the 'bands' key: it is not an array"
                )],
            );
        }
    };
    let mut logs = Vec::new();
    let mut bands: Vec<DeclaredBand> = Vec::new();
    for raw in rows {
        let Ok(raw) = serde_json::from_value::<RawBand>(raw) else {
            logs.push(format!(
                "{plugin_id}: a declared band is not an object; skipping the band"
            ));
            continue;
        };
        for key in raw.unknown.keys() {
            logs.push(format!("{plugin_id}: ignoring unknown band key '{key}'"));
        }
        let declared = match build_band(plugin_id, raw) {
            Ok(declared) => declared,
            Err(line) => {
                logs.push(line);
                continue;
            }
        };
        if bands.iter().any(|kept| kept.id == declared.id) {
            logs.push(format!(
                "{plugin_id}: band '{}' declared twice; keeping the first",
                declared.id
            ));
            continue;
        }
        bands.push(declared);
    }
    (bands, logs)
}

/// One declared band from its raw row; `Err` is the row's whole log
/// line. The checks run in the order a reader meets the keys and the
/// first fault returns, so a row carrying several costs one line.
fn build_band(plugin_id: &str, raw: RawBand) -> Result<DeclaredBand, String> {
    let id = match raw.id {
        serde_json::Value::String(id) => id,
        serde_json::Value::Null => {
            return Err(format!(
                "{plugin_id}: a declared band is missing its 'id'; skipping the band"
            ));
        }
        _ => {
            return Err(format!(
                "{plugin_id}: a declared band has an 'id' that is not a string; \
                 skipping the band"
            ));
        }
    };
    let line = |body: String| format!("{plugin_id}: band '{id}' {body}; skipping the band");
    if !valid_command_name(&id) {
        return Err(line(format!(
            "has an id that would not register: names are lowercase slugs \
             (letters, digits, hyphens) up to {MAX_COMMAND_NAME_LEN} characters"
        )));
    }
    if id == SHELL_BAND_ID {
        return Err(line("is the shell's own id".to_owned()));
    }
    let bad_edge = || line("has an 'edge' that is not 'top', 'bottom', or 'free'".to_owned());
    let edge = match raw.edge {
        serde_json::Value::Null => DeclaredEdge::Free,
        serde_json::Value::String(word) => match word.as_str() {
            "top" => DeclaredEdge::Top,
            "bottom" => DeclaredEdge::Bottom,
            "free" => DeclaredEdge::Free,
            _ => return Err(bad_edge()),
        },
        _ => return Err(bad_edge()),
    };
    Ok(DeclaredBand { id, edge })
}

/// The `panels` key's scan (panel-float spec): one row in, one
/// declared Panel out, or one line, the first fault the row carries.
/// A duplicate id keeps the first row that stood. Two plugins
/// declaring one Panel id is not the scan's call: both declarations
/// stand, and the Panel registry merges them.
fn declared_panels(
    plugin_id: &str,
    raw_panels: serde_json::Value,
) -> (Vec<DeclaredPanel>, Vec<String>) {
    let rows = match raw_panels {
        serde_json::Value::Null => Vec::new(),
        serde_json::Value::Array(rows) => rows,
        _ => {
            return (
                Vec::new(),
                vec![format!(
                    "{plugin_id}: ignoring the 'panels' key: it is not an array"
                )],
            );
        }
    };
    let mut logs = Vec::new();
    let mut panels: Vec<DeclaredPanel> = Vec::new();
    for raw in rows {
        let Ok(raw) = serde_json::from_value::<RawPanel>(raw) else {
            logs.push(format!(
                "{plugin_id}: a declared panel is not an object; skipping the panel"
            ));
            continue;
        };
        for key in raw.unknown.keys() {
            logs.push(format!("{plugin_id}: ignoring unknown panel key '{key}'"));
        }
        let declared = match build_panel(plugin_id, raw) {
            Ok(declared) => declared,
            Err(line) => {
                logs.push(line);
                continue;
            }
        };
        if panels.iter().any(|kept| kept.id == declared.id) {
            logs.push(format!(
                "{plugin_id}: panel '{}' declared twice; keeping the first",
                declared.id
            ));
            continue;
        }
        panels.push(declared);
    }
    (panels, logs)
}

/// One declared Panel from its raw row; `Err` is the row's whole log
/// line. The checks run in the order a reader meets the keys and the
/// first fault returns, so a row carrying several costs one line. A
/// title is read empty when nothing shows of it, so a window is never
/// titled by whitespace alone.
fn build_panel(plugin_id: &str, raw: RawPanel) -> Result<DeclaredPanel, String> {
    let id = match raw.id {
        serde_json::Value::String(id) => id,
        serde_json::Value::Null => {
            return Err(format!(
                "{plugin_id}: a declared panel is missing its 'id'; skipping the panel"
            ));
        }
        _ => {
            return Err(format!(
                "{plugin_id}: a declared panel has an 'id' that is not a string; \
                 skipping the panel"
            ));
        }
    };
    let line = |body: String| format!("{plugin_id}: panel '{id}' {body}; skipping the panel");
    if !valid_command_name(&id) {
        return Err(line(format!(
            "has an id that would not register: names are lowercase slugs \
             (letters, digits, hyphens) up to {MAX_COMMAND_NAME_LEN} characters"
        )));
    }
    let title = match raw.title {
        serde_json::Value::String(title) if !title.trim().is_empty() => title,
        serde_json::Value::String(_) => return Err(line("has an empty 'title'".to_owned())),
        _ => return Err(line("is missing its 'title'".to_owned())),
    };
    let bad_act = || line("has an 'on_summon' that is not 'reveal' or 'float'".to_owned());
    let on_summon = match raw.on_summon {
        serde_json::Value::Null => SummonAct::Reveal,
        serde_json::Value::String(word) => match word.as_str() {
            "reveal" => SummonAct::Reveal,
            "float" => SummonAct::Float,
            _ => return Err(bad_act()),
        },
        _ => return Err(bad_act()),
    };
    Ok(DeclaredPanel {
        id,
        title,
        on_summon,
    })
}

/// The `menu` array's scan (context-menu-rows spec): one row in, one
/// declared menu row out — or one line, the first fault the row
/// carries. A row runs only a command this manifest declares, and two
/// rows may not share one: the first row that stands keeps it. Which
/// rows show is not the scan's — the user's list judges that when the
/// menu opens.
fn declared_menu(
    plugin_id: &str,
    raw_menu: Vec<RawMenuRow>,
    commands: &[DeclaredCommand],
) -> (Vec<DeclaredMenuRow>, Vec<String>) {
    let mut logs = Vec::new();
    let mut menu: Vec<DeclaredMenuRow> = Vec::new();
    for raw in raw_menu {
        for key in raw.unknown.keys() {
            logs.push(format!(
                "{plugin_id}: ignoring unknown menu-row key '{key}'"
            ));
        }
        let declared = match build_menu_row(plugin_id, raw, commands, &menu) {
            Ok(declared) => declared,
            Err(line) => {
                logs.push(line);
                continue;
            }
        };
        menu.push(declared);
    }
    (menu, logs)
}

/// One declared menu row from its raw row; `Err` is the row's whole log
/// line. The checks run in the order a reader meets the keys — the
/// label, then the command (missing, mistyped, undeclared, or one a
/// standing row already runs), then `when` — and the first fault
/// returns, so a row carrying several costs one line.
fn build_menu_row(
    plugin_id: &str,
    raw: RawMenuRow,
    commands: &[DeclaredCommand],
    standing: &[DeclaredMenuRow],
) -> Result<DeclaredMenuRow, String> {
    let label = match raw.label {
        serde_json::Value::String(label) if !label.trim().is_empty() => label,
        serde_json::Value::String(_) => {
            return Err(format!(
                "{plugin_id}: a menu row has a blank 'label'; skipping the row"
            ));
        }
        serde_json::Value::Null => {
            return Err(format!(
                "{plugin_id}: a menu row is missing its 'label'; skipping the row"
            ));
        }
        _ => {
            return Err(format!(
                "{plugin_id}: a menu row has a 'label' that is not a string; skipping the row"
            ));
        }
    };
    let line = |body: String| format!("{plugin_id}: menu row '{label}' {body}; skipping the row");
    let command = match raw.command {
        serde_json::Value::String(command) => command,
        serde_json::Value::Null => return Err(line("is missing its 'command'".to_owned())),
        _ => return Err(line("has a 'command' that is not a string".to_owned())),
    };
    if !commands.iter().any(|declared| declared.id == command) {
        return Err(line(format!(
            "names command '{command}' the manifest does not declare"
        )));
    }
    if standing.iter().any(|row| row.command == command) {
        return Err(line(format!("repeats command '{command}'")));
    }
    let bad_when = || line("has a 'when' that is not 'selection' or 'word'".to_owned());
    let condition = match raw.condition {
        serde_json::Value::Null => MenuWhen::Always,
        serde_json::Value::String(word) => match word.as_str() {
            "selection" => MenuWhen::Selection,
            "word" => MenuWhen::Word,
            _ => return Err(bad_when()),
        },
        _ => return Err(bad_when()),
    };
    Ok(DeclaredMenuRow {
        label,
        command,
        condition,
    })
}

/// The `tab-menu` array's scan (plugin-tab-menu spec): one row in, one
/// declared tab-menu row out — or one line, the first fault the row
/// carries. A row runs only a command this manifest declares, and two
/// rows may not share one: the first row that stands keeps it. The
/// command may also stand on a `menu` row, the two keys being two
/// menus.
fn declared_tab_menu(
    plugin_id: &str,
    raw_tab_menu: Vec<RawTabMenuRow>,
    commands: &[DeclaredCommand],
) -> (Vec<DeclaredTabMenuRow>, Vec<String>) {
    let mut logs = Vec::new();
    let mut tab_menu: Vec<DeclaredTabMenuRow> = Vec::new();
    for raw in raw_tab_menu {
        // A `when` is the row's own refusal, at its place in the fault
        // order; logged here too, it would cost the row a second line.
        for key in raw.unknown.keys().filter(|key| key.as_str() != "when") {
            logs.push(format!(
                "{plugin_id}: ignoring unknown tab-menu-row key '{key}'"
            ));
        }
        let declared = match build_tab_menu_row(plugin_id, raw, commands, &tab_menu) {
            Ok(declared) => declared,
            Err(line) => {
                logs.push(line);
                continue;
            }
        };
        tab_menu.push(declared);
    }
    (tab_menu, logs)
}

/// One declared tab-menu row from its raw row; `Err` is the row's whole
/// log line. The checks run in the order a reader meets the keys — the
/// label, then the command (missing, mistyped, undeclared, or one a
/// standing row already runs), then `when` — and the first fault
/// returns, so a row carrying several costs one line.
fn build_tab_menu_row(
    plugin_id: &str,
    raw: RawTabMenuRow,
    commands: &[DeclaredCommand],
    standing: &[DeclaredTabMenuRow],
) -> Result<DeclaredTabMenuRow, String> {
    let label = match raw.label {
        serde_json::Value::String(label) if !label.trim().is_empty() => label,
        serde_json::Value::String(_) => {
            return Err(format!(
                "{plugin_id}: a tab-menu row has a blank 'label'; skipping the row"
            ));
        }
        serde_json::Value::Null => {
            return Err(format!(
                "{plugin_id}: a tab-menu row is missing its 'label'; skipping the row"
            ));
        }
        _ => {
            return Err(format!(
                "{plugin_id}: a tab-menu row has a 'label' that is not a string; skipping the row"
            ));
        }
    };
    let line =
        |body: String| format!("{plugin_id}: tab-menu row '{label}' {body}; skipping the row");
    let command = match raw.command {
        serde_json::Value::String(command) => command,
        serde_json::Value::Null => return Err(line("is missing its 'command'".to_owned())),
        _ => return Err(line("has a 'command' that is not a string".to_owned())),
    };
    if !commands.iter().any(|declared| declared.id == command) {
        return Err(line(format!(
            "names command '{command}' the manifest does not declare"
        )));
    }
    if standing.iter().any(|row| row.command == command) {
        return Err(line(format!("repeats command '{command}'")));
    }
    // A tab-menu row always shows. The host cannot honor a condition
    // on it, and a silently ignored `when` would mislead its author.
    if raw.unknown.contains_key("when") {
        return Err(line("has a 'when'; tab-menu rows always show".to_owned()));
    }
    Ok(DeclaredTabMenuRow { label, command })
}

/// The `permissions` array's scan (clipboard-signal spec): one entry
/// in, one permission out, or one line. An unknown slug grants nothing,
/// and so does an entry that is not a string; a slug declared twice
/// keeps the first entry that stood, the scan's rule for a duplicate
/// command id.
fn declared_permissions(
    plugin_id: &str,
    raw_permissions: Vec<serde_json::Value>,
) -> (Vec<Permission>, Vec<String>) {
    let mut logs = Vec::new();
    let mut permissions: Vec<Permission> = Vec::new();
    for raw in raw_permissions {
        let serde_json::Value::String(slug) = raw else {
            logs.push(format!(
                "{plugin_id}: ignoring a permission that is not a string"
            ));
            continue;
        };
        let Some(permission) = permission_of(&slug) else {
            logs.push(format!("{plugin_id}: ignoring unknown permission '{slug}'"));
            continue;
        };
        if permissions.contains(&permission) {
            logs.push(format!(
                "{plugin_id}: permission '{}' declared twice; keeping the first",
                permission.slug()
            ));
            continue;
        }
        permissions.push(permission);
    }
    (permissions, logs)
}

/// One declared profile from its raw row; `Err` is the row's whole log
/// line. The checks run in the order a reader meets the keys and the
/// first fault returns, so a row carrying several still costs one line.
fn build_profile(plugin_id: &str, raw: RawProfile) -> Result<DeclaredProfile, String> {
    let id = match raw.id {
        serde_json::Value::String(id) => id,
        serde_json::Value::Null => {
            return Err(format!(
                "{plugin_id}: a declared profile is missing its 'id'; skipping the profile"
            ));
        }
        _ => {
            return Err(format!(
                "{plugin_id}: a declared profile has an 'id' that is not a string; \
                 skipping the profile"
            ));
        }
    };
    let line = |body: String| format!("{plugin_id}: profile '{id}' {body}; skipping the profile");
    if !valid_command_name(&id) {
        return Err(line(format!(
            "has an id that would not register: names are lowercase slugs \
             (letters, digits, hyphens) up to {MAX_COMMAND_NAME_LEN} characters"
        )));
    }
    let name = match raw.name {
        serde_json::Value::String(name) if !name.trim().is_empty() => name,
        serde_json::Value::String(_) | serde_json::Value::Null => {
            return Err(line("has a blank 'name'".to_owned()));
        }
        _ => return Err(line("has a 'name' that is not a string".to_owned())),
    };
    let command = match raw.command {
        serde_json::Value::String(command) if command_line_parts(&command).is_some() => command,
        serde_json::Value::String(_) | serde_json::Value::Null => {
            return Err(line("has a 'command' with no program to run".to_owned()));
        }
        _ => return Err(line("has a 'command' that is not a string".to_owned())),
    };
    let cwd = optional_text(&raw.cwd, "cwd")
        .map_err(line)?
        .filter(|path| !path.trim().is_empty())
        .map(PathBuf::from);
    let env = declared_env(&raw.env).map_err(line)?;
    let color_scheme = optional_text(&raw.color_scheme, "color-scheme")
        .map_err(line)?
        .map(str::to_owned);
    let font_size = optional_whole_number::<u16>(&raw.font_size, "font-size", u64::from(u16::MAX))
        .map_err(line)?;
    let scrollback_lines = optional_whole_number::<u32>(
        &raw.scrollback_lines,
        "scrollback-lines",
        u64::from(u32::MAX),
    )
    .map_err(line)?;
    Ok(DeclaredProfile {
        id,
        profile: Profile {
            name,
            command,
            cwd,
            color_scheme,
            env,
            font_size,
            font_name: None,
            opacity: None,
            scrollback_lines,
            input_mode: None,
            // A manifest v1 declaration declares no pane-option key
            // (profile-pane-options): every one follows the global.
            input_ghost: None,
            input_menu: None,
            input_auto_popup: None,
            input_descriptions: None,
            input_badges: None,
            input_icons: None,
            input_argument_hint: None,
            input_compact_rows: None,
            autosuggestions_paths_enabled: None,
            autosuggestions_commands_enabled: None,
            autosuggestions_history_context: None,
            autosuggestions_delay_ms: None,
            images_enabled: None,
            shell_integration: None,
            bell_notification_enabled: None,
            close_confirmation_enabled: None,
            plugins: None,
        },
    })
}

/// A declaration's optional text field: `None` when absent or `null`,
/// the text when it is a string, and `Err` naming the key when it is
/// neither.
fn optional_text<'a>(value: &'a serde_json::Value, key: &str) -> Result<Option<&'a str>, String> {
    match value {
        serde_json::Value::Null => Ok(None),
        serde_json::Value::String(text) => Ok(Some(text)),
        _ => Err(format!("has a '{key}' that is not a string")),
    }
}

/// A declaration's optional whole-number field, read as `T`: `None`
/// when absent or `null`, the number when it is a whole one `T` holds,
/// and `Err` naming the key and its bound (`max`) otherwise.
fn optional_whole_number<T: TryFrom<u64>>(
    value: &serde_json::Value,
    key: &str,
    max: u64,
) -> Result<Option<T>, String> {
    if value.is_null() {
        return Ok(None);
    }
    value
        .as_u64()
        .and_then(|number| T::try_from(number).ok())
        .map(Some)
        .ok_or_else(|| format!("has a '{key}' that is not a whole number from 0 to {max}"))
}

/// A declaration's `env`: `None` when absent, `null`, or empty; the
/// pairs when every value is a string; `Err` naming the key otherwise.
fn declared_env(value: &serde_json::Value) -> Result<Option<BTreeMap<String, String>>, String> {
    let wrong = || "has an 'env' that is not an object of strings".to_owned();
    if value.is_null() {
        return Ok(None);
    }
    let Some(entries) = value.as_object() else {
        return Err(wrong());
    };
    let Some(entries) = entries
        .iter()
        .map(|(key, value)| value.as_str().map(|text| (key.clone(), text.to_owned())))
        .collect::<Option<BTreeMap<_, _>>>()
    else {
        return Err(wrong());
    };
    Ok((!entries.is_empty()).then_some(entries))
}

/// The six-type vocabulary's parse: `None` is an unknown type word or
/// an enum row without a usable value list.
fn build_setting_kind(kind_word: &str, enum_values: Option<&[String]>) -> Option<SettingKind> {
    Some(match kind_word {
        "boolean" => SettingKind::Boolean { default: false },
        "string" => SettingKind::String {
            default: String::new(),
        },
        "number" => SettingKind::Number { default: 0.0 },
        "enum" => SettingKind::Enum {
            values: enum_values?.to_vec(),
            default: enum_values?.first().cloned()?,
        },
        "array" => SettingKind::Array {
            default: Vec::new(),
        },
        "object" => SettingKind::Object {
            default: serde_json::Map::new(),
        },
        _ => return None,
    })
}

/// Whether `value` is a valid value for `kind` — the store's merge
/// (PM4's ctx carry) and the manifest's own default validation share
/// one check. The enum row's value must also be one of its declared
/// words.
pub fn value_matches_kind(kind: &SettingKind, value: &serde_json::Value) -> bool {
    match kind {
        SettingKind::Boolean { .. } => value.is_boolean(),
        SettingKind::String { .. } => value.is_string(),
        SettingKind::Number { .. } => value.is_number(),
        SettingKind::Enum { values, .. } => value
            .as_str()
            .is_some_and(|text| values.iter().any(|v| v == text)),
        SettingKind::Array { .. } => value.is_array(),
        SettingKind::Object { .. } => value.is_object(),
    }
}

/// A matched default promoted into the kind, keeping the declared
/// vocabulary (`values`) on enum rows.
fn with_default(kind: &SettingKind, value: &serde_json::Value) -> SettingKind {
    match kind {
        SettingKind::Boolean { .. } => SettingKind::Boolean {
            default: value.as_bool().unwrap_or_default(),
        },
        SettingKind::String { .. } => SettingKind::String {
            default: value.as_str().unwrap_or_default().to_owned(),
        },
        SettingKind::Number { .. } => SettingKind::Number {
            default: value.as_f64().unwrap_or_default(),
        },
        SettingKind::Enum { values, .. } => SettingKind::Enum {
            values: values.clone(),
            default: value.as_str().unwrap_or_default().to_owned(),
        },
        SettingKind::Array { .. } => SettingKind::Array {
            default: value.as_array().cloned().unwrap_or_default(),
        },
        SettingKind::Object { .. } => SettingKind::Object {
            default: value.as_object().cloned().unwrap_or_default(),
        },
    }
}

/// The settings store's typed shape: `{ "<plugin-id>": { "<key>":
/// <typed value> } }`. Row-type validation happens where the rows are
/// known (the merge, the editors); the store is the transport.
pub type StoreValues = BTreeMap<String, BTreeMap<String, serde_json::Value>>;

/// Read the store file, tolerantly: a missing file is the empty store
/// (the first run), a malformed file or a wrong-shaped entry is one
/// log line and the rest of the store still loads.
pub fn read_store(path: &Path) -> (StoreValues, Vec<String>) {
    read_values(path, STORE_FILE_NAME)
}

/// Read a store file of the two stores' one shape, tolerantly: a
/// missing file is the empty store (the first run), a malformed file,
/// a non-object root, or a wrong-shaped entry is one log line naming
/// the file and the rest of the store still loads.
fn read_values(path: &Path, file_name: &str) -> (StoreValues, Vec<String>) {
    let bytes = match fs::read_to_string(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return (StoreValues::new(), Vec::new());
        }
        Err(err) => {
            return (
                StoreValues::new(),
                vec![format!("{file_name} unreadable: {err}; starting empty")],
            );
        }
    };
    let root: serde_json::Value = match serde_json::from_str(&bytes) {
        Ok(root) => root,
        Err(err) => {
            return (
                StoreValues::new(),
                vec![format!(
                    "{file_name} is not valid JSON: {err}; starting empty"
                )],
            );
        }
    };
    let Some(root) = root.as_object() else {
        return (
            StoreValues::new(),
            vec![format!("{file_name} is not an object; starting empty")],
        );
    };
    let mut values = StoreValues::new();
    let mut logs = Vec::new();
    for (plugin_id, entry) in root {
        let Some(rows) = entry.as_object() else {
            logs.push(format!(
                "{file_name}: dropping '{plugin_id}' entries (expected an object)"
            ));
            continue;
        };
        values.insert(plugin_id.clone(), rows.clone().into_iter().collect());
    }
    (values, logs)
}

/// Write the store atomically: serialize, write the sibling temp
/// file, rename over the target — a torn write never lands.
///
/// # Errors
///
/// The serialization or the filesystem's write/rename, verbatim.
pub fn write_store(path: &Path, values: &StoreValues) -> io::Result<()> {
    write_values(path, values, STORE_FILE_NAME)
}

/// Write one store file atomically: serialize, write the sibling temp
/// file, rename over the target — a torn write never lands. `file_name`
/// is the fallback that names the temp file for a path without one.
fn write_values(path: &Path, values: &StoreValues, file_name: &str) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(values)?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(file_name);
    let temp = path.with_file_name(format!("{file_name}.tmp"));
    fs::write(&temp, bytes)?;
    fs::rename(&temp, path)?;
    Ok(())
}

/// The state store's shape: `{ "<plugin-id>": { "<key>": <value> } }`,
/// the settings store's own shape over a different file.
pub type StateValues = BTreeMap<String, BTreeMap<String, serde_json::Value>>;

/// Read the state file, tolerantly — the settings store's own rules
/// over its own file: a missing file is the empty store, a malformed
/// file, a non-object root, or a wrong-shaped plugin entry is one log
/// line naming the file and the rest still loads.
pub fn read_state(path: &Path) -> (StateValues, Vec<String>) {
    read_values(path, STATE_FILE_NAME)
}

/// Write the state file atomically, the settings store's own
/// discipline: serialize, write the sibling temp file, rename over the
/// target — a torn write never lands.
///
/// # Errors
///
/// The serialization or the filesystem's write/rename, verbatim.
pub fn write_state(path: &Path, values: &StateValues) -> io::Result<()> {
    write_values(path, values, STATE_FILE_NAME)
}

/// The state store's caps, per plugin: at most
/// [`MAX_STATE_KEYS_PER_PLUGIN`] keys, a key at most
/// [`MAX_STATE_KEY_BYTES`] of UTF-8, a value at most
/// [`MAX_STATE_VALUE_BYTES`] of serialized JSON. Past one: one log
/// line and nothing written.
pub const MAX_STATE_KEYS_PER_PLUGIN: usize = 256;
/// The most bytes one state key may carry.
pub const MAX_STATE_KEY_BYTES: usize = 128;
/// The most bytes of serialized JSON one state value may carry.
pub const MAX_STATE_VALUE_BYTES: usize = 64 * 1024;

/// The cap a state `set` would break — the reason its one log line
/// carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateCap {
    /// The key is past [`MAX_STATE_KEY_BYTES`].
    KeyBytes,
    /// The value serializes past [`MAX_STATE_VALUE_BYTES`].
    ValueBytes,
    /// The write would leave the plugin past [`MAX_STATE_KEYS_PER_PLUGIN`].
    KeyCount,
}

impl fmt::Display for StateCap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeyBytes => write!(f, "a key is at most {MAX_STATE_KEY_BYTES} bytes"),
            Self::ValueBytes => {
                write!(
                    f,
                    "a value is at most {MAX_STATE_VALUE_BYTES} bytes of JSON"
                )
            }
            Self::KeyCount => {
                write!(f, "a plugin keeps at most {MAX_STATE_KEYS_PER_PLUGIN} keys")
            }
        }
    }
}

/// The first cap a state `set` would break, in key, value, count
/// order — `None` when the write fits. `keys_after` is the plugin's
/// key count once the write lands: a new key adds one, an overwritten
/// key adds none.
pub fn state_cap_broken(
    key: &str,
    value: &serde_json::Value,
    keys_after: usize,
) -> Option<StateCap> {
    if key.len() > MAX_STATE_KEY_BYTES {
        return Some(StateCap::KeyBytes);
    }
    if value.to_string().len() > MAX_STATE_VALUE_BYTES {
        return Some(StateCap::ValueBytes);
    }
    (keys_after > MAX_STATE_KEYS_PER_PLUGIN).then_some(StateCap::KeyCount)
}

/// One declared row resolved against the store (plugin-manifest PM5):
/// the row as the Plugins page and the ctx carry both read it — the
/// stored value when it matches the row's type, the row's default
/// otherwise. The merge's one copy: the host's logging wrap and the
/// row source share it, so an editor's seed and a dispatch's ctx can
/// never disagree.
pub fn resolved_row_value(
    kind: &SettingKind,
    stored: Option<&serde_json::Value>,
) -> serde_json::Value {
    match stored {
        Some(value) if value_matches_kind(kind, value) => value.clone(),
        _ => kind.default_value(),
    }
}

/// One row of the Plugins page's source: the declared row with its
/// current value resolved against the store.
#[derive(Debug, Clone, PartialEq)]
pub struct PluginSettingRow {
    pub key: String,
    pub label: String,
    pub kind: SettingKind,
    pub description: Option<String>,
    pub value: serde_json::Value,
}

/// One plugin's group of the Plugins page's source: the display name
/// over the dir id (the manifest's `"name"` overrides display only),
/// the declared rows in declaration order.
#[derive(Debug, Clone, PartialEq)]
pub struct PluginGroup {
    pub id: String,
    pub display_name: String,
    pub rows: Vec<PluginSettingRow>,
    /// The profiles the plugin offers (profile-contrib PR3), in
    /// declaration order, each read against the user's live profiles.
    pub profiles: Vec<ProfileOffer>,
    /// The permissions the plugin declares (clipboard-signal spec), in
    /// declaration order: the card's lines under its name.
    pub permissions: Vec<Permission>,
}

/// The Plugins page's row source (PM5): the scan's declared rows over
/// the store's current values, one group per plugin that declares at
/// least one row, one offered profile (profile-contrib PR3), or one
/// permission (clipboard-signal spec), in dir order — no interpreter,
/// no host state. The offers' statuses read the user's live
/// `profiles`, `default`, and `user_schemes` — the profile form's
/// planner's own arguments — so the page never holds a status the list
/// has moved past. The page renders from this and nothing else, so the
/// headless pins cover everything the window can show.
pub fn settings_rows(
    manifests: &[ScannedPlugin],
    values: &StoreValues,
    profiles: &[Profile],
    default: Option<&str>,
    user_schemes: &[UserScheme],
) -> Vec<PluginGroup> {
    manifests
        .iter()
        .filter(|plugin| {
            !plugin.settings.is_empty()
                || !plugin.profiles.is_empty()
                || !plugin.permissions.is_empty()
        })
        .map(|plugin| {
            let stored = values.get(&plugin.id);
            let rows = plugin
                .settings
                .iter()
                .map(|row| PluginSettingRow {
                    key: row.key.clone(),
                    label: row.label.clone(),
                    kind: row.kind.clone(),
                    description: row.description.clone(),
                    value: resolved_row_value(
                        &row.kind,
                        stored.and_then(|rows| rows.get(&row.key)),
                    ),
                })
                .collect();
            PluginGroup {
                id: plugin.id.clone(),
                display_name: plugin
                    .display_name
                    .clone()
                    .unwrap_or_else(|| plugin.id.clone()),
                rows,
                profiles: plugin_offers(plugin, profiles, default, user_schemes),
                permissions: plugin.permissions.clone(),
            }
        })
        .collect()
}

/// The permitted set (clipboard-signal spec): the ids of the plugins
/// that declare `clipboard-watch`, in dir order. Pure, and the only
/// place the set is computed: the shell feeds it to the host's watch,
/// and the host reads its audience off its own scan.
pub fn clipboard_watchers(manifests: &[ScannedPlugin]) -> BTreeSet<String> {
    manifests
        .iter()
        .filter(|plugin| plugin.permissions.contains(&Permission::ClipboardWatch))
        .map(|plugin| plugin.id.clone())
        .collect()
}

/// The permitted set (clickable-text spec, link-hooks Task 1): the ids
/// of the plugins that declare `link-watch`, in dir order. Pure, and
/// the only place the set is computed: the shell sends a hover only
/// while the set is not empty, and the host reads its audience off its
/// own scan.
pub fn link_watchers(manifests: &[ScannedPlugin]) -> BTreeSet<String> {
    manifests
        .iter()
        .filter(|plugin| plugin.permissions.contains(&Permission::LinkWatch))
        .map(|plugin| plugin.id.clone())
        .collect()
}

/// Where one declared profile stands against the user's profiles
/// (profile-contrib PR2) — matched by name, the profile's id. Read
/// off the plan the profile form's planner makes for the declaration
/// ([`plan_profile_offer`]); no rule of its own.
#[derive(Debug, Clone, PartialEq)]
pub enum OfferStatus {
    /// No profile carries the name.
    Addable,
    /// The user's profile of that name equals the declaration.
    Added,
    /// The user's profile of that name differs.
    UpdateAvailable,
    /// The profile form's planner rejects the declaration against the
    /// live list; the reason is the form's own copy.
    Refused(String),
}

/// One offered profile as the Plugins page lists it (profile-contrib
/// PR2): which plugin offers it, the declaration, and where it stands.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileOffer {
    pub plugin_id: String,
    /// The plugin's display name: the manifest's `"name"` over the
    /// dir id.
    pub display_name: String,
    pub declared: DeclaredProfile,
    pub status: OfferStatus,
}

/// Every profile the scanned plugins offer (profile-contrib PR2): one
/// row per declared profile, dir order then declaration order, each
/// read against the user's live profiles — no interpreter, no host
/// state. Nothing here is a profile of the user's: an offer runs
/// nothing until it is accepted on the Plugins page.
pub fn profile_offers(
    manifests: &[ScannedPlugin],
    profiles: &[Profile],
    default: Option<&str>,
    user_schemes: &[UserScheme],
) -> Vec<ProfileOffer> {
    manifests
        .iter()
        .flat_map(|plugin| plugin_offers(plugin, profiles, default, user_schemes))
        .collect()
}

/// The plan one offered profile's accept gesture makes (profile-contrib
/// PR3): the offer is re-read from the live scan by the plugin's id
/// and its own, and planned against the live list — so nothing a card
/// showed when it rendered is trusted at the click. `None` when no
/// plugin of that id declares a profile of that id any more. A `Write`
/// is the gesture's write; every other plan is one line and no write.
pub fn offer_plan<'a>(
    manifests: &'a [ScannedPlugin],
    plugin_id: &str,
    offer_id: &str,
    profiles: &[Profile],
    default: Option<&str>,
    user_schemes: &[UserScheme],
) -> Option<(&'a DeclaredProfile, ProfileSavePlan)> {
    let declared = manifests
        .iter()
        .find(|plugin| plugin.id == plugin_id)
        .and_then(|plugin| {
            plugin
                .profiles
                .iter()
                .find(|declared| declared.id == offer_id)
        })?;
    Some((
        declared,
        plan_profile_offer(declared, profiles, default, user_schemes),
    ))
}

/// One plugin's declared profiles as offers.
fn plugin_offers(
    plugin: &ScannedPlugin,
    profiles: &[Profile],
    default: Option<&str>,
    user_schemes: &[UserScheme],
) -> Vec<ProfileOffer> {
    plugin
        .profiles
        .iter()
        .map(|declared| {
            let same_named = profile_named(profiles, &declared.profile.name);
            let plan = plan_profile_offer(declared, profiles, default, user_schemes);
            ProfileOffer {
                plugin_id: plugin.id.clone(),
                display_name: plugin
                    .display_name
                    .clone()
                    .unwrap_or_else(|| plugin.id.clone()),
                declared: declared.clone(),
                status: offer_status(&plan, same_named.is_some()),
            }
        })
        .collect()
}

/// The status a declaration's plan leaves it in.
fn offer_status(plan: &ProfileSavePlan, same_named: bool) -> OfferStatus {
    match plan {
        ProfileSavePlan::Write { .. } if same_named => OfferStatus::UpdateAvailable,
        // `StaleEdit` needs an edit index past the list. The index
        // comes from that very list, so no call reaches it; one that
        // somehow did would show an Add whose click re-plans and
        // writes nothing.
        ProfileSavePlan::Write { .. } | ProfileSavePlan::StaleEdit => OfferStatus::Addable,
        ProfileSavePlan::Unchanged => OfferStatus::Added,
        ProfileSavePlan::Invalid { errors } => OfferStatus::Refused(
            errors
                .first()
                .map_or_else(String::new, |(_, error)| error.message().to_owned()),
        ),
    }
}

#[cfg(test)]
mod tests;

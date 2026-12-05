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
mod tests {
    use super::*;
    use serde_json::json;

    /// A per-test scratch directory under the system temp dir with a
    /// process- and test-unique name, removed (best-effort) on drop —
    /// the slots/theme-files tests' own shape.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let unique = format!(
                "dropterm-plugins-manifest-{tag}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            );
            let path = std::env::temp_dir().join(unique);
            fs::create_dir_all(&path).expect("create scratch dir");
            Self(path)
        }

        fn plugin(&self, id: &str) -> PathBuf {
            let dir = self.0.join(id);
            fs::create_dir_all(&dir).expect("create plugin dir");
            dir
        }

        fn write(&self, relative: &str, contents: &str) {
            let path = self.0.join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("create parent dir");
            }
            fs::write(path, contents).expect("write fixture file");
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    /// The spec's example manifest, extended with one row of every
    /// remaining type — the full-vocabulary parse pin.
    const FULL_MANIFEST: &str = r#"{
        "name": "Uptime helpers",
        "commands": [
            { "id": "paste-uptime", "description": "Paste system uptime into the pane" }
        ],
        "settings": [
            { "key": "uptime-format", "type": "enum", "label": "Format",
              "default": "pretty", "enum": ["pretty", "seconds"],
              "description": "How the uptime renders" },
            { "key": "prefix", "type": "string", "label": "Prefix", "default": "" },
            { "key": "enabled", "type": "boolean", "label": "Enabled", "default": true },
            { "key": "interval", "type": "number", "label": "Interval", "default": 2.5 },
            { "key": "tags", "type": "array", "label": "Tags", "default": ["a", 1] },
            { "key": "layout", "type": "object", "label": "Layout",
              "default": { "side": "left" } }
        ],
        "activation": ["on_startup"]
    }"#;

    #[test]
    fn empty_dir_scans_empty_silently() {
        let dir = TempDir::new("empty");
        let scan = scan(&dir.0);
        assert!(scan.plugins.is_empty());
        assert!(scan.logs.is_empty());
    }

    #[test]
    fn stray_non_lua_files_stay_silent() {
        let dir = TempDir::new("stray");
        dir.write("README.md", "notes");
        dir.write("notes.txt", "notes");
        let scan = scan(&dir.0);
        assert!(scan.plugins.is_empty());
        assert!(scan.logs.is_empty());
    }

    #[test]
    fn loose_lua_skipped_with_one_line() {
        let dir = TempDir::new("loose");
        dir.write("loose.lua", "print('hi')");
        let scan = scan(&dir.0);
        assert!(scan.plugins.is_empty());
        assert_eq!(
            scan.logs,
            vec![
                "skipped loose loose.lua: plugins are plugin dirs now \
                 (plugins/<id>/plugin.lua); see docs/docs/plugins.md"
                    .to_owned()
            ]
        );
    }

    #[test]
    fn non_slug_dir_skipped_with_one_line() {
        let dir = TempDir::new("non-slug");
        dir.plugin("Uptime");
        dir.plugin("up_time");
        let scan = scan(&dir.0);
        assert!(scan.plugins.is_empty());
        assert_eq!(
            scan.logs,
            vec![
                "skipped Uptime: not a plugin id (lowercase letters, digits, hyphens, \
                 up to 64 characters); see docs/docs/plugins.md"
                    .to_owned(),
                "skipped up_time: not a plugin id (lowercase letters, digits, hyphens, \
                 up to 64 characters); see docs/docs/plugins.md"
                    .to_owned(),
            ]
        );
    }

    #[test]
    fn manifest_less_dir_is_eager_with_nudge() {
        let dir = TempDir::new("eager");
        let plugin = dir.plugin("foo");
        fs::write(plugin.join(SCRIPT_FILE_NAME), "print('hi')").expect("write script");
        let scan = scan(&dir.0);
        assert_eq!(scan.logs.len(), 1);
        assert!(
            scan.logs[0].contains("docs/docs/plugins.md"),
            "the nudge names the docs anchor"
        );
        assert_eq!(scan.plugins.len(), 1);
        let plugin = &scan.plugins[0];
        assert_eq!(plugin.id, "foo");
        assert!(!plugin.has_manifest);
        assert!(plugin.has_script);
        assert_eq!(plugin.activation, Activation::AtStartup);
        assert!(plugin.commands.is_empty());
        assert!(plugin.settings.is_empty());
    }

    #[test]
    fn malformed_manifest_skips_plugin_with_one_line() {
        let dir = TempDir::new("malformed");
        let plugin = dir.plugin("bad");
        fs::write(plugin.join(MANIFEST_FILE_NAME), "{ not json").expect("write manifest");
        let scan = scan(&dir.0);
        assert!(scan.plugins.is_empty());
        assert_eq!(scan.logs.len(), 1);
        assert!(
            scan.logs[0].starts_with("skipped bad: plugin.json: "),
            "the skip names the plugin and the manifest: {:?}",
            scan.logs[0]
        );
    }

    #[test]
    fn unreadable_manifest_file_skips_with_one_line() {
        let dir = TempDir::new("unreadable");
        let plugin = dir.plugin("weird");
        fs::create_dir_all(plugin.join(MANIFEST_FILE_NAME)).expect("manifest as a dir");
        let scan = scan(&dir.0);
        assert!(scan.plugins.is_empty());
        assert_eq!(scan.logs.len(), 1);
        assert!(
            scan.logs[0].starts_with("skipped weird: plugin.json unreadable: "),
            "{:?}",
            scan.logs[0]
        );
    }

    #[test]
    fn full_vocabulary_manifest_parses_exactly() {
        let dir = TempDir::new("full");
        let plugin = dir.plugin("uptime-helpers");
        fs::write(plugin.join(MANIFEST_FILE_NAME), FULL_MANIFEST).expect("write manifest");
        let scan = scan(&dir.0);
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        assert_eq!(scan.plugins.len(), 1);
        let plugin = &scan.plugins[0];
        assert_eq!(plugin.id, "uptime-helpers");
        assert_eq!(plugin.display_name.as_deref(), Some("Uptime helpers"));
        assert!(plugin.has_manifest);
        assert!(!plugin.has_script);
        assert_eq!(plugin.activation, Activation::AtStartup);
        assert_eq!(
            plugin.commands,
            vec![DeclaredCommand {
                id: "paste-uptime".to_owned(),
                description: "Paste system uptime into the pane".to_owned(),
            }]
        );
        assert_eq!(plugin.settings.len(), 6);
        assert_eq!(
            plugin.settings[0].kind,
            SettingKind::Enum {
                values: vec!["pretty".to_owned(), "seconds".to_owned()],
                default: "pretty".to_owned(),
            }
        );
        assert_eq!(
            plugin.settings[1].kind,
            SettingKind::String {
                default: String::new()
            }
        );
        assert_eq!(
            plugin.settings[2].kind,
            SettingKind::Boolean { default: true }
        );
        assert_eq!(
            plugin.settings[3].kind,
            SettingKind::Number { default: 2.5 }
        );
        assert_eq!(
            plugin.settings[4].kind,
            SettingKind::Array {
                default: vec![json!("a"), json!(1)]
            }
        );
        let mut layout = serde_json::Map::new();
        layout.insert("side".to_owned(), json!("left"));
        assert_eq!(
            plugin.settings[5].kind,
            SettingKind::Object { default: layout }
        );
    }

    #[test]
    fn derived_activation_event_carries_the_slug() {
        let command = DeclaredCommand {
            id: "paste-uptime".to_owned(),
            description: String::new(),
        };
        assert_eq!(command.activation_event(), "on_command:paste-uptime");
    }

    #[test]
    fn unknown_manifest_keys_ignored_with_one_line_each() {
        let dir = TempDir::new("unknown-keys");
        let plugin = dir.plugin("p");
        fs::write(
            plugin.join(MANIFEST_FILE_NAME),
            r#"{
                "name": "P",
                "on-startup-note": true,
                "commands": [
                    { "id": "go", "description": "d", "extra": 1 }
                ],
                "settings": [
                    { "key": "k", "type": "string", "label": "L", "widget": {} }
                ]
            }"#,
        )
        .expect("write manifest");
        let scan = scan(&dir.0);
        assert_eq!(scan.plugins.len(), 1);
        assert_eq!(
            scan.logs,
            vec![
                "p: ignoring unknown manifest key 'on-startup-note'".to_owned(),
                "p: ignoring unknown command key 'extra'".to_owned(),
                "p: ignoring unknown setting key 'widget'".to_owned(),
            ]
        );
    }

    /// The `$schema` key is the editor's pointer to the manifest's
    /// shape, so the top level tolerates it without a line. Inside a
    /// row it is an unknown key like any other.
    #[test]
    fn the_schema_key_is_tolerated_at_the_top_level_alone() {
        let dir = TempDir::new("schema-key");
        let plugin = dir.plugin("p");
        fs::write(
            plugin.join(MANIFEST_FILE_NAME),
            r#"{
                "$schema": "https://example.com/plugin.schema.json",
                "name": "P",
                "settings": [
                    { "key": "k", "type": "string", "label": "L", "$schema": "x" }
                ]
            }"#,
        )
        .expect("write manifest");
        let scan = scan(&dir.0);
        assert_eq!(scan.plugins.len(), 1);
        assert_eq!(
            scan.logs,
            vec!["p: ignoring unknown setting key '$schema'".to_owned()]
        );
    }

    #[test]
    fn duplicate_command_ids_keep_the_first_with_one_line() {
        let dir = TempDir::new("dup-command");
        let plugin = dir.plugin("p");
        fs::write(
            plugin.join(MANIFEST_FILE_NAME),
            r#"{
                "commands": [
                    { "id": "go", "description": "first" },
                    { "id": "go", "description": "second" }
                ]
            }"#,
        )
        .expect("write manifest");
        let scan = scan(&dir.0);
        assert_eq!(
            scan.plugins[0].commands,
            vec![DeclaredCommand {
                id: "go".to_owned(),
                description: "first".to_owned(),
            }]
        );
        assert_eq!(
            scan.logs,
            vec!["p: manifest command 'go' declared twice; keeping the first".to_owned()]
        );
    }

    #[test]
    fn duplicate_setting_keys_keep_the_first_with_one_line() {
        let dir = TempDir::new("dup-setting");
        let plugin = dir.plugin("p");
        fs::write(
            plugin.join(MANIFEST_FILE_NAME),
            r#"{
                "settings": [
                    { "key": "k", "type": "string", "label": "L" },
                    { "key": "k", "type": "boolean", "label": "M" }
                ]
            }"#,
        )
        .expect("write manifest");
        let scan = scan(&dir.0);
        assert_eq!(scan.plugins[0].settings.len(), 1);
        assert_eq!(
            scan.logs,
            vec!["p: setting 'k' declared twice; keeping the first".to_owned()]
        );
    }

    #[test]
    fn invalid_command_ids_reject_the_entry_with_one_line() {
        let dir = TempDir::new("bad-command");
        let plugin = dir.plugin("p");
        fs::write(
            plugin.join(MANIFEST_FILE_NAME),
            r#"{ "commands": [ { "id": "Bad Id", "description": "d" } ] }"#,
        )
        .expect("write manifest");
        let scan = scan(&dir.0);
        assert!(scan.plugins[0].commands.is_empty());
        assert_eq!(
            scan.logs,
            vec![
                "p: manifest command 'Bad Id' would not register: names are lowercase \
                 slugs (letters, digits, hyphens) up to 64 characters"
                    .to_owned()
            ]
        );
    }

    #[test]
    fn commands_missing_required_fields_reject_the_entry_with_one_line() {
        let dir = TempDir::new("missing-command");
        let plugin = dir.plugin("p");
        fs::write(
            plugin.join(MANIFEST_FILE_NAME),
            r#"{
                "commands": [
                    { "description": "no id" },
                    { "id": "ok" }
                ]
            }"#,
        )
        .expect("write manifest");
        let scan = scan(&dir.0);
        assert!(scan.plugins[0].commands.is_empty());
        assert_eq!(
            scan.logs,
            vec![
                "p: a manifest command is missing its 'id'; skipping the command".to_owned(),
                "p: manifest command 'ok' is missing its 'description'; skipping the command"
                    .to_owned(),
            ]
        );
    }

    #[test]
    fn settings_rows_missing_required_fields_reject_the_row_with_one_line() {
        let dir = TempDir::new("missing-setting");
        let plugin = dir.plugin("p");
        fs::write(
            plugin.join(MANIFEST_FILE_NAME),
            r#"{
                "settings": [
                    { "type": "string", "label": "no key" },
                    { "key": "k", "label": "no type" },
                    { "key": "k2", "type": "string" },
                    { "key": "k3", "type": "widget", "label": "L" }
                ]
            }"#,
        )
        .expect("write manifest");
        let scan = scan(&dir.0);
        assert!(scan.plugins[0].settings.is_empty());
        assert_eq!(
            scan.logs,
            vec![
                "p: a settings row is missing its 'key'; skipping the row".to_owned(),
                "p: setting 'k' is missing its 'type'; skipping the row".to_owned(),
                "p: setting 'k2' is missing its 'label'; skipping the row".to_owned(),
                "p: setting 'k3' has an unknown type 'widget'; skipping the row".to_owned(),
            ]
        );
    }

    #[test]
    fn enum_row_without_values_is_skipped_with_one_line() {
        let dir = TempDir::new("enum-empty");
        let plugin = dir.plugin("p");
        fs::write(
            plugin.join(MANIFEST_FILE_NAME),
            r#"{
                "settings": [
                    { "key": "e", "type": "enum", "label": "E" },
                    { "key": "e2", "type": "enum", "label": "E", "enum": [] }
                ]
            }"#,
        )
        .expect("write manifest");
        let scan = scan(&dir.0);
        assert!(scan.plugins[0].settings.is_empty());
        assert_eq!(
            scan.logs,
            vec![
                "p: setting 'e' needs a non-empty 'enum' list; skipping the row".to_owned(),
                "p: setting 'e2' needs a non-empty 'enum' list; skipping the row".to_owned(),
            ]
        );
    }

    #[test]
    fn wrong_typed_defaults_fall_to_the_builtin_with_one_line() {
        let dir = TempDir::new("bad-default");
        let plugin = dir.plugin("p");
        fs::write(
            plugin.join(MANIFEST_FILE_NAME),
            r#"{
                "settings": [
                    { "key": "b", "type": "boolean", "label": "B", "default": "yes" },
                    { "key": "s", "type": "string", "label": "S", "default": 5 },
                    { "key": "n", "type": "number", "label": "N", "default": "3" },
                    { "key": "e", "type": "enum", "label": "E", "default": "bogus",
                      "enum": ["one", "two"] },
                    { "key": "a", "type": "array", "label": "A", "default": {} },
                    { "key": "o", "type": "object", "label": "O", "default": [] }
                ]
            }"#,
        )
        .expect("write manifest");
        let scan = scan(&dir.0);
        let settings = &scan.plugins[0].settings;
        assert_eq!(settings[0].kind, SettingKind::Boolean { default: false });
        assert_eq!(
            settings[1].kind,
            SettingKind::String {
                default: String::new()
            }
        );
        assert_eq!(settings[2].kind, SettingKind::Number { default: 0.0 });
        assert_eq!(
            settings[3].kind,
            SettingKind::Enum {
                values: vec!["one".to_owned(), "two".to_owned()],
                default: "one".to_owned(),
            }
        );
        assert_eq!(
            settings[4].kind,
            SettingKind::Array {
                default: Vec::new()
            }
        );
        assert_eq!(
            settings[5].kind,
            SettingKind::Object {
                default: serde_json::Map::new()
            }
        );
        assert_eq!(scan.logs.len(), 6, "{:?}", scan.logs);
        assert!(
            scan.logs
                .iter()
                .all(|line| line.ends_with("default is the wrong type; using the builtin default")),
            "{:?}",
            scan.logs
        );
    }

    #[test]
    fn missing_defaults_use_the_builtin_silently() {
        let dir = TempDir::new("no-default");
        let plugin = dir.plugin("p");
        fs::write(
            plugin.join(MANIFEST_FILE_NAME),
            r#"{
                "settings": [
                    { "key": "b", "type": "boolean", "label": "B" },
                    { "key": "s", "type": "string", "label": "S" },
                    { "key": "e", "type": "enum", "label": "E", "enum": ["x"] }
                ]
            }"#,
        )
        .expect("write manifest");
        let scan = scan(&dir.0);
        let settings = &scan.plugins[0].settings;
        assert_eq!(settings[0].kind, SettingKind::Boolean { default: false });
        assert_eq!(
            settings[1].kind,
            SettingKind::String {
                default: String::new()
            }
        );
        assert_eq!(
            settings[2].kind,
            SettingKind::Enum {
                values: vec!["x".to_owned()],
                default: "x".to_owned(),
            }
        );
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    }

    #[test]
    fn activation_tokens_resolve_with_the_strongest_winning() {
        let manifest = |activation: &str| {
            format!(
                r#"{{ "commands": [{{ "id": "go", "description": "d" }}], "activation": {activation} }}"#
            )
        };
        let resolve = |activation: &str| {
            let dir = TempDir::new("activation");
            let plugin = dir.plugin("p");
            fs::write(plugin.join(MANIFEST_FILE_NAME), manifest(activation))
                .expect("write manifest");
            scan(&dir.0)
        };
        assert_eq!(
            resolve(r#"["on_startup"]"#).plugins[0].activation,
            Activation::AtStartup
        );
        assert_eq!(
            resolve(r#"["on_startup_finished"]"#).plugins[0].activation,
            Activation::AfterStartup
        );
        assert_eq!(
            resolve(r#"["on_startup", "on_startup_finished"]"#).plugins[0].activation,
            Activation::AtStartup
        );
        assert_eq!(
            resolve(r#"["on_startup_finished", "on_startup"]"#).plugins[0].activation,
            Activation::AtStartup
        );
        // No explicit token with declared commands: lazy.
        assert_eq!(resolve("[]").plugins[0].activation, Activation::Lazy);
        // Unknown tokens log and are ignored.
        let scan = resolve(r#"["on_gaze"]"#);
        assert_eq!(scan.plugins[0].activation, Activation::Lazy);
        assert_eq!(
            scan.logs,
            vec!["p: ignoring unknown activation 'on_gaze'".to_owned()]
        );
    }

    #[test]
    fn scan_orders_plugins_by_dir_name() {
        let dir = TempDir::new("ordering");
        for id in ["zeta", "alpha", "mid"] {
            let plugin = dir.plugin(id);
            fs::write(plugin.join(SCRIPT_FILE_NAME), "print('hi')").expect("write script");
        }
        let scan = scan(&dir.0);
        let ids: Vec<&str> = scan.plugins.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["alpha", "mid", "zeta"]);
    }

    #[test]
    fn deeper_nesting_is_ignored() {
        let dir = TempDir::new("nesting");
        let plugin = dir.plugin("outer");
        fs::write(plugin.join(MANIFEST_FILE_NAME), r#"{ "name": "Outer" }"#)
            .expect("write manifest");
        fs::create_dir_all(plugin.join("inner")).expect("create nested dir");
        fs::write(
            plugin.join("inner").join(SCRIPT_FILE_NAME),
            "print('nested')",
        )
        .expect("write nested script");
        let scan = scan(&dir.0);
        assert_eq!(scan.plugins.len(), 1);
        assert_eq!(scan.plugins[0].id, "outer");
        assert!(!scan.plugins[0].has_script, "nested plugin.lua is not seen");
    }

    #[test]
    fn missing_store_reads_empty_silently() {
        let dir = TempDir::new("store-missing");
        let (values, logs) = read_store(&dir.0.join(STORE_FILE_NAME));
        assert!(values.is_empty());
        assert!(logs.is_empty());
    }

    #[test]
    fn malformed_store_reads_empty_with_one_line() {
        let dir = TempDir::new("store-bad");
        dir.write(STORE_FILE_NAME, "{");
        let (values, logs) = read_store(&dir.0.join(STORE_FILE_NAME));
        assert!(values.is_empty());
        assert_eq!(logs.len(), 1);
        assert!(
            logs[0].starts_with("plugins-settings.json is not valid JSON: "),
            "{logs:?}"
        );
    }

    #[test]
    fn non_object_store_root_reads_empty_with_one_line() {
        let dir = TempDir::new("store-array");
        dir.write(STORE_FILE_NAME, "[]");
        let (values, logs) = read_store(&dir.0.join(STORE_FILE_NAME));
        assert!(values.is_empty());
        assert_eq!(
            logs,
            vec!["plugins-settings.json is not an object; starting empty".to_owned()]
        );
    }

    #[test]
    fn non_object_store_entry_dropped_with_one_line() {
        let dir = TempDir::new("store-entry");
        dir.write(STORE_FILE_NAME, r#"{ "good": { "k": true }, "p": 5 }"#);
        let (values, logs) = read_store(&dir.0.join(STORE_FILE_NAME));
        assert_eq!(values.len(), 1);
        assert!(values.contains_key("good"));
        assert_eq!(
            logs,
            vec!["plugins-settings.json: dropping 'p' entries (expected an object)".to_owned()]
        );
    }

    #[test]
    fn store_round_trips_every_settings_type() {
        let dir = TempDir::new("store-roundtrip");
        let path = dir.0.join(STORE_FILE_NAME);
        let mut values = StoreValues::new();
        let mut rows = BTreeMap::new();
        rows.insert("b".to_owned(), json!(true));
        rows.insert("s".to_owned(), json!("text"));
        rows.insert("n".to_owned(), json!(2.5));
        rows.insert("e".to_owned(), json!("pretty"));
        rows.insert("a".to_owned(), json!([1, "x"]));
        rows.insert("o".to_owned(), json!({ "k": null }));
        values.insert("p".to_owned(), rows);

        write_store(&path, &values).expect("write store");
        let (read_back, logs) = read_store(&path);
        assert!(logs.is_empty(), "{logs:?}");
        assert_eq!(read_back, values);
    }

    #[test]
    fn store_write_is_atomic_and_overwrites() {
        let dir = TempDir::new("store-atomic");
        let path = dir.0.join(STORE_FILE_NAME);
        let mut first = StoreValues::new();
        first.insert(
            "p".to_owned(),
            BTreeMap::from([("k".to_owned(), json!("first"))]),
        );
        write_store(&path, &first).expect("first write");
        let mut second = StoreValues::new();
        second.insert(
            "p".to_owned(),
            BTreeMap::from([("k".to_owned(), json!("second"))]),
        );
        write_store(&path, &second).expect("second write");

        let (values, _) = read_store(&path);
        assert_eq!(
            values["p"]["k"],
            json!("second"),
            "the rename replaced the file"
        );
        let leftovers: Vec<_> = fs::read_dir(&dir.0)
            .expect("read dir")
            .filter_map(|entry| {
                let name = entry.expect("entry").file_name().into_string().ok()?;
                Path::new(&name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("tmp"))
                    .then_some(name)
            })
            .collect();
        assert!(
            leftovers.is_empty(),
            "no temp file left behind: {leftovers:?}"
        );
    }

    // --- the state store and its caps (plugin-storage STO1) ---

    /// One store of a single plugin holding one key, the shape the
    /// write tests hand back and forth.
    fn one_key_state(plugin: &str, key: &str, value: serde_json::Value) -> StateValues {
        StateValues::from([(plugin.to_owned(), BTreeMap::from([(key.to_owned(), value)]))])
    }

    #[test]
    fn missing_state_reads_empty_silently() {
        let dir = TempDir::new("state-missing");
        let (values, logs) = read_state(&dir.0.join(STATE_FILE_NAME));
        assert!(values.is_empty());
        assert!(logs.is_empty());
    }

    #[test]
    fn malformed_state_reads_empty_with_one_line_naming_the_file() {
        let dir = TempDir::new("state-bad");
        dir.write(STATE_FILE_NAME, "{");
        let (values, logs) = read_state(&dir.0.join(STATE_FILE_NAME));
        assert!(values.is_empty());
        assert_eq!(logs.len(), 1, "{logs:?}");
        assert!(
            logs[0].starts_with("plugins-state.json is not valid JSON: "),
            "{logs:?}"
        );
    }

    #[test]
    fn non_object_state_root_reads_empty_with_one_line_naming_the_file() {
        let dir = TempDir::new("state-array");
        dir.write(STATE_FILE_NAME, r#"["p"]"#);
        let (values, logs) = read_state(&dir.0.join(STATE_FILE_NAME));
        assert!(values.is_empty());
        assert_eq!(
            logs,
            vec!["plugins-state.json is not an object; starting empty".to_owned()]
        );
    }

    #[test]
    fn wrong_shaped_state_entries_are_one_line_each_and_the_rest_loads() {
        let dir = TempDir::new("state-entry");
        dir.write(
            STATE_FILE_NAME,
            r#"{ "good": { "runs": 3, "last-run": { "at": 7, "ok": true } },
                "bad": 5, "worse": [] }"#,
        );
        let (values, logs) = read_state(&dir.0.join(STATE_FILE_NAME));
        assert_eq!(values.keys().collect::<Vec<_>>(), vec!["good"]);
        assert_eq!(values["good"]["runs"], json!(3));
        assert_eq!(values["good"]["last-run"], json!({ "at": 7, "ok": true }));
        assert_eq!(
            logs,
            vec![
                "plugins-state.json: dropping 'bad' entries (expected an object)".to_owned(),
                "plugins-state.json: dropping 'worse' entries (expected an object)".to_owned(),
            ]
        );
    }

    #[test]
    fn state_round_trips_every_storable_type_and_writes_pretty() {
        let dir = TempDir::new("state-roundtrip");
        let path = dir.0.join(STATE_FILE_NAME);
        let plugin = BTreeMap::from([
            ("runs".to_owned(), json!(4)),
            ("ratio".to_owned(), json!(2.5)),
            ("ok".to_owned(), json!(true)),
            ("name".to_owned(), json!("x")),
            ("tags".to_owned(), json!(["a", 1])),
            (
                "last-run".to_owned(),
                json!({ "at": 1_735_000_000_i64, "ok": true }),
            ),
            ("nothing".to_owned(), json!({})),
        ]);
        let mut values = StateValues::new();
        values.insert("uptime-helpers".to_owned(), plugin);
        values.insert("quiet".to_owned(), BTreeMap::new());

        write_state(&path, &values).expect("write state");
        let text = fs::read_to_string(&path).expect("read the file back");
        assert!(
            text.starts_with(concat!(
                "{\n  \"quiet\": {},\n  \"uptime-helpers\": {\n",
                "    \"last-run\": {\n      \"at\": 1735000000,\n      \"ok\": true\n    },\n",
                "    \"name\": \"x\",\n    \"nothing\": {},\n",
            )),
            "pretty-printed, two-space indent, keys sorted: {text:?}"
        );
        let (read_back, logs) = read_state(&path);
        assert!(logs.is_empty(), "{logs:?}");
        assert_eq!(read_back, values);
    }

    #[test]
    fn state_write_replaces_whole_and_leaves_no_temp_file() {
        let dir = TempDir::new("state-atomic");
        let path = dir.0.join(STATE_FILE_NAME);
        let first = one_key_state("p", "k", json!("first"));
        write_state(&path, &first).expect("first write");
        let second = one_key_state("q", "k", json!("second"));
        write_state(&path, &second).expect("second write");

        let (values, logs) = read_state(&path);
        assert!(logs.is_empty(), "{logs:?}");
        assert_eq!(values, second, "the rename replaced the file whole");
        let entries: Vec<String> = fs::read_dir(&dir.0)
            .expect("read dir")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .into_string()
                    .expect("a UTF-8 name")
            })
            .collect();
        assert_eq!(
            entries,
            vec![STATE_FILE_NAME.to_owned()],
            "no temp file left behind"
        );
    }

    #[test]
    fn a_state_write_that_cannot_start_leaves_the_target_untouched() {
        let dir = TempDir::new("state-torn");
        let path = dir.0.join(STATE_FILE_NAME);
        let first = one_key_state("p", "k", json!("first"));
        write_state(&path, &first).expect("first write");
        // The temp path occupied by a directory: the write fails before
        // any byte of the target moves.
        fs::create_dir_all(dir.0.join(format!("{STATE_FILE_NAME}.tmp")))
            .expect("the temp path as a dir");
        let second = one_key_state("p", "k", json!("second"));

        assert!(
            write_state(&path, &second).is_err(),
            "the temp file cannot be written over a directory"
        );
        let (values, logs) = read_state(&path);
        assert!(logs.is_empty(), "{logs:?}");
        assert_eq!(values, first, "a failed write never touches the target");
    }

    #[test]
    fn the_state_caps_are_the_ruled_numbers() {
        assert_eq!(MAX_STATE_KEYS_PER_PLUGIN, 256);
        assert_eq!(MAX_STATE_KEY_BYTES, 128);
        assert_eq!(MAX_STATE_VALUE_BYTES, 64 * 1024);
    }

    #[test]
    fn a_state_key_of_128_bytes_passes_and_one_byte_more_refuses() {
        let fits = "k".repeat(MAX_STATE_KEY_BYTES);
        assert_eq!(state_cap_broken(&fits, &json!(1), 1), None);
        assert_eq!(
            state_cap_broken(&"k".repeat(MAX_STATE_KEY_BYTES + 1), &json!(1), 1),
            Some(StateCap::KeyBytes)
        );
        // Bytes, not characters: two-byte letters count double.
        assert_eq!(state_cap_broken(&"é".repeat(64), &json!(1), 1), None);
        assert_eq!(
            state_cap_broken(&"é".repeat(65), &json!(1), 1),
            Some(StateCap::KeyBytes)
        );
    }

    #[test]
    fn a_state_value_of_64_kib_passes_and_one_byte_more_refuses() {
        // A JSON string of n plain characters serializes to n + 2 bytes.
        let fits = json!("x".repeat(MAX_STATE_VALUE_BYTES - 2));
        assert_eq!(state_cap_broken("k", &fits, 1), None);
        let over = json!("x".repeat(MAX_STATE_VALUE_BYTES - 1));
        assert_eq!(state_cap_broken("k", &over, 1), Some(StateCap::ValueBytes));
    }

    #[test]
    fn a_plugins_256th_key_passes_and_a_257th_refuses() {
        assert_eq!(
            state_cap_broken("k", &json!(1), MAX_STATE_KEYS_PER_PLUGIN),
            None
        );
        assert_eq!(
            state_cap_broken("k", &json!(1), MAX_STATE_KEYS_PER_PLUGIN + 1),
            Some(StateCap::KeyCount)
        );
    }

    #[test]
    fn a_broken_cap_is_reported_alone_in_key_value_count_order() {
        // Every cap broken at once still costs its one line: the first
        // in check order.
        assert_eq!(
            state_cap_broken(
                &"k".repeat(MAX_STATE_KEY_BYTES + 1),
                &json!("x".repeat(MAX_STATE_VALUE_BYTES)),
                MAX_STATE_KEYS_PER_PLUGIN + 1,
            ),
            Some(StateCap::KeyBytes)
        );
        assert_eq!(
            state_cap_broken(
                "k",
                &json!("x".repeat(MAX_STATE_VALUE_BYTES)),
                MAX_STATE_KEYS_PER_PLUGIN + 1,
            ),
            Some(StateCap::ValueBytes)
        );
    }

    #[test]
    fn each_cap_names_itself_for_its_log_line() {
        assert_eq!(StateCap::KeyBytes.to_string(), "a key is at most 128 bytes");
        assert_eq!(
            StateCap::ValueBytes.to_string(),
            "a value is at most 65536 bytes of JSON"
        );
        assert_eq!(
            StateCap::KeyCount.to_string(),
            "a plugin keeps at most 256 keys"
        );
    }

    // --- the row source (plugin-manifest PM5) ---

    fn plugin_with_row(
        id: &str,
        name: Option<&str>,
        key: &str,
        kind: SettingKind,
    ) -> ScannedPlugin {
        ScannedPlugin {
            id: id.to_owned(),
            display_name: name.map(std::borrow::ToOwned::to_owned),
            has_script: true,
            has_manifest: true,
            activation: Activation::Lazy,
            commands: Vec::new(),
            styles: Vec::new(),
            profiles: Vec::new(),
            bands: Vec::new(),
            panels: Vec::new(),
            menu: Vec::new(),
            tab_menu: Vec::new(),
            permissions: Vec::new(),
            embedded: false,
            settings: vec![DeclaredSetting {
                key: key.to_owned(),
                label: format!("{key} label"),
                kind,
                description: None,
            }],
        }
    }

    #[test]
    fn the_row_source_groups_in_dir_order_with_the_display_name_over_the_id() {
        let manifests = vec![
            plugin_with_row(
                "uptime-helpers",
                Some("Uptime helpers"),
                "prefix",
                SettingKind::String {
                    default: String::new(),
                },
            ),
            plugin_with_row(
                "plain",
                None,
                "enabled",
                SettingKind::Boolean { default: false },
            ),
        ];
        let groups = settings_rows(&manifests, &StoreValues::new(), &[], None, &[]);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].id, "uptime-helpers");
        assert_eq!(groups[0].display_name, "Uptime helpers");
        assert_eq!(groups[1].id, "plain");
        assert_eq!(groups[1].display_name, "plain");
        assert_eq!(groups[0].rows[0].key, "prefix");
    }

    #[test]
    fn the_row_source_resolves_stored_values_and_falls_to_defaults() {
        let manifests = vec![plugin_with_row(
            "p",
            None,
            "enabled",
            SettingKind::Boolean { default: false },
        )];
        // Stored and valid: the value wins.
        let mut values = StoreValues::new();
        values.insert(
            "p".to_owned(),
            BTreeMap::from([("enabled".to_owned(), json!(true))]),
        );
        assert_eq!(
            settings_rows(&manifests, &values, &[], None, &[])[0].rows[0].value,
            json!(true)
        );
        // Stored and wrong-typed: the default stands.
        values.insert(
            "p".to_owned(),
            BTreeMap::from([("enabled".to_owned(), json!("yes"))]),
        );
        assert_eq!(
            settings_rows(&manifests, &values, &[], None, &[])[0].rows[0].value,
            json!(false)
        );
        // Unset: the default.
        values.remove("p");
        assert_eq!(
            settings_rows(&manifests, &values, &[], None, &[])[0].rows[0].value,
            json!(false)
        );
    }

    #[test]
    fn plugins_without_declared_rows_take_no_group() {
        let mut silent =
            plugin_with_row("quiet", None, "k", SettingKind::Boolean { default: false });
        silent.settings.clear();
        let manifests = vec![
            silent,
            plugin_with_row("loud", None, "k", SettingKind::Boolean { default: false }),
        ];
        let groups = settings_rows(&manifests, &StoreValues::new(), &[], None, &[]);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].id, "loud");
    }
    // --- the styles source (style-engine SE3) ---

    #[test]
    fn styles_rules_parse_into_the_scan_with_their_origin() {
        let dir = TempDir::new("styles");
        let plugin = dir.plugin("tabber");
        fs::write(
            plugin.join(MANIFEST_FILE_NAME),
            r#"{ "styles": [
                { "selector": "tab.active", "declarations": { "color": "accent", "font-weight": "bold" } },
                { "selector": "band.right", "declarations": { "color": "red" } }
            ] }"#,
        )
        .expect("write manifest");
        let scan = scan(&dir.0);
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        let plugin = &scan.plugins[0];
        assert_eq!(plugin.styles.len(), 2);
        assert_eq!(
            plugin.styles[0].origin,
            crate::core::style_engine::RuleOrigin::Manifest {
                plugin: "tabber".to_owned()
            }
        );
        let (selector, declarations) = (&plugin.styles[0].selector, &plugin.styles[0].declarations);
        assert_eq!(
            *selector,
            crate::core::style_engine::parse_selector("tab.active").expect("parses")
        );
        assert_eq!(declarations.len(), 2);
    }

    #[test]
    fn every_bad_style_rule_drops_with_one_line_and_the_rest_stand() {
        let dir = TempDir::new("badstyles");
        let plugin = dir.plugin("sloppy");
        fs::write(
            plugin.join(MANIFEST_FILE_NAME),
            r#"{ "styles": [
                { "selector": ".warn", "declarations": { "color": "red" }, "bogus": 1 },
                { "selector": "", "declarations": { "color": "red" } },
                { "selector": "a>span", "declarations": { "color": "red" } },
                { "selector": ".empty", "declarations": {} },
                { "selector": ".fine", "declarations": { "font-weight": "bold" } }
            ] }"#,
        )
        .expect("write manifest");
        let scan = scan(&dir.0);
        let plugin = &scan.plugins[0];
        // The unknown key warned; the rule stands.
        assert_eq!(plugin.styles.len(), 2);
        assert_eq!(
            plugin.styles[0].selector,
            crate::core::style_engine::parse_selector(".warn").expect("parses")
        );
        assert_eq!(
            plugin.styles[1].selector,
            crate::core::style_engine::parse_selector(".fine").expect("parses")
        );
        // One line per dropped rule, each naming the plugin.
        let drops: Vec<&String> = scan
            .logs
            .iter()
            .filter(|line| line.contains("sloppy:"))
            .collect();
        assert_eq!(drops.len(), 4, "{:?}", scan.logs);
        assert!(
            scan.logs
                .iter()
                .any(|l| l.contains("the selector '' does not parse"))
        );
        assert!(
            scan.logs
                .iter()
                .any(|l| l.contains("does not parse: the character '>'"))
        );
        assert!(
            scan.logs
                .iter()
                .any(|l| l.contains("the rule carries no usable declarations"))
        );
        assert!(
            scan.logs
                .iter()
                .any(|l| l.contains("ignoring unknown style-rule key 'bogus'"))
        );
        assert!(
            !scan
                .logs
                .iter()
                .any(|l| l.contains("ignoring unknown style property 'frob'")),
            "a declaration drop names itself at the rule's level, not the manifest's"
        );
    }

    // --- declared profiles: the `profiles` key and its scan
    // (profile-contrib PR1) ---

    /// The docs' example manifest, verbatim (docs/docs/plugin-manifest.md,
    /// "Profiles"): one plugin offering one profile.
    const PROFILES_EXAMPLE: &str = r#"{
  "name": "Ops helpers",
  "profiles": [
    {
      "id": "web-prod",
      "name": "web-prod",
      "command": "ssh web-prod",
      "env": { "TERM": "xterm-256color" }
    }
  ]
}"#;

    /// One plugin dir `p` over `manifest`, scanned.
    fn scan_of(tag: &str, manifest: &str) -> PluginScan {
        let dir = TempDir::new(tag);
        let plugin = dir.plugin("p");
        fs::write(plugin.join(MANIFEST_FILE_NAME), manifest).expect("write manifest");
        scan(&dir.0)
    }

    /// The one declared profile a scan holds — for the pins whose
    /// manifest offers exactly one row.
    fn the_one_profile(scan: &PluginScan) -> &DeclaredProfile {
        assert_eq!(scan.plugins.len(), 1, "{:?}", scan.plugins);
        assert_eq!(
            scan.plugins[0].profiles.len(),
            1,
            "{:?}",
            scan.plugins[0].profiles
        );
        &scan.plugins[0].profiles[0]
    }

    #[test]
    fn the_specs_example_parses_into_one_declared_profile() {
        let scan = scan_of("profile-example", PROFILES_EXAMPLE);
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        let plugin = &scan.plugins[0];
        assert_eq!(plugin.display_name.as_deref(), Some("Ops helpers"));
        assert_eq!(
            plugin.profiles,
            vec![DeclaredProfile {
                id: "web-prod".to_owned(),
                profile: Profile {
                    name: "web-prod".to_owned(),
                    command: "ssh web-prod".to_owned(),
                    cwd: None,
                    color_scheme: None,
                    env: Some(BTreeMap::from([(
                        "TERM".to_owned(),
                        "xterm-256color".to_owned()
                    )])),
                    font_size: None,
                    scrollback_lines: None,
                    input_mode: None,
                    plugins: None,
                    font_name: None,
                    opacity: None,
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
                },
            }]
        );
    }

    #[test]
    fn a_declared_profile_carries_every_optional_field() {
        let scan = scan_of(
            "profile-full",
            r#"{ "profiles": [ {
                "id": "web-prod", "name": "web-prod", "command": "ssh web-prod",
                "cwd": "/srv/web", "color-scheme": "Dracula", "font-size": 12,
                "scrollback-lines": 50000,
                "env": { "TERM": "xterm-256color", "LC_ALL": "C" }
            } ] }"#,
        );
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        let profile = &the_one_profile(&scan).profile;
        assert_eq!(profile.cwd.as_deref(), Some(Path::new("/srv/web")));
        assert_eq!(profile.color_scheme.as_deref(), Some("Dracula"));
        assert_eq!(profile.font_size, Some(12));
        assert_eq!(profile.scrollback_lines, Some(50_000));
        let env = profile.env.as_ref().expect("the declared env");
        assert_eq!(env.get("TERM").map(String::as_str), Some("xterm-256color"));
        assert_eq!(env.get("LC_ALL").map(String::as_str), Some("C"));
        // A declaration has no input-mode field (the form has no row
        // for it either): an added profile follows the global pick.
        assert_eq!(profile.input_mode, None);
    }

    #[test]
    fn absent_null_and_empty_optional_fields_read_unset() {
        // The three ways a manifest says "nothing here" — an absent
        // key, an explicit `null`, an empty object, a blank path —
        // all read as the profile's unset shape, `None`.
        let scan = scan_of(
            "profile-unset",
            r#"{ "profiles": [ {
                "id": "bare", "name": "bare", "command": "htop"
            }, {
                "id": "null", "name": "null", "command": "htop",
                "cwd": null, "env": null, "color-scheme": null,
                "font-size": null, "scrollback-lines": null
            }, {
                "id": "empty", "name": "empty", "command": "htop",
                "cwd": "  ", "env": {}
            } ] }"#,
        );
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        for declared in &scan.plugins[0].profiles {
            let unset: &Profile = &declared.profile;
            assert_eq!(unset.cwd, None, "{}", declared.id);
            assert_eq!(unset.env, None, "{}", declared.id);
            assert_eq!(unset.color_scheme, None, "{}", declared.id);
            assert_eq!(unset.font_size, None, "{}", declared.id);
            assert_eq!(unset.scrollback_lines, None, "{}", declared.id);
        }
        assert_eq!(scan.plugins[0].profiles.len(), 3);
    }

    #[test]
    fn a_profile_row_without_a_string_id_costs_one_line() {
        // Missing, and present but not a string: each row is skipped
        // with its one line, and a line cannot name an id its row
        // never gave.
        let scan = scan_of(
            "profile-no-id",
            r#"{ "profiles": [
                { "name": "a", "command": "true" },
                { "id": 7, "name": "b", "command": "true" }
            ] }"#,
        );
        assert!(scan.plugins[0].profiles.is_empty());
        assert_eq!(
            scan.logs,
            vec![
                "p: a declared profile is missing its 'id'; skipping the profile".to_owned(),
                "p: a declared profile has an 'id' that is not a string; skipping the profile"
                    .to_owned(),
            ]
        );
    }

    #[test]
    fn a_non_slug_profile_id_costs_one_line() {
        let scan = scan_of(
            "profile-bad-id",
            r#"{ "profiles": [ { "id": "Web Prod", "name": "web-prod",
                                 "command": "ssh web-prod" } ] }"#,
        );
        assert!(scan.plugins[0].profiles.is_empty());
        assert_eq!(
            scan.logs,
            vec![
                "p: profile 'Web Prod' has an id that would not register: names are \
                 lowercase slugs (letters, digits, hyphens) up to 64 characters; \
                 skipping the profile"
                    .to_owned()
            ]
        );
    }

    #[test]
    fn a_duplicate_profile_id_keeps_the_first_with_one_line() {
        let scan = scan_of(
            "profile-dup-id",
            r#"{ "profiles": [
                { "id": "web-prod", "name": "first", "command": "ssh first" },
                { "id": "web-prod", "name": "second", "command": "ssh second" }
            ] }"#,
        );
        assert_eq!(the_one_profile(&scan).profile.name, "first");
        assert_eq!(
            scan.logs,
            vec!["p: profile 'web-prod' declared twice; keeping the first".to_owned()]
        );
    }

    #[test]
    fn a_broken_row_does_not_reserve_its_id() {
        // "Keeping the first" keeps the first row that stood: a row
        // skipped for its own fault was never kept, so its id is free
        // for the next row carrying it.
        let scan = scan_of(
            "profile-dup-after-broken",
            r#"{ "profiles": [
                { "id": "web-prod", "command": "ssh nowhere" },
                { "id": "web-prod", "name": "web-prod", "command": "ssh web-prod" }
            ] }"#,
        );
        assert_eq!(the_one_profile(&scan).profile.command, "ssh web-prod");
        assert_eq!(
            scan.logs,
            vec!["p: profile 'web-prod' has a blank 'name'; skipping the profile".to_owned()]
        );
    }

    #[test]
    fn a_blank_profile_name_costs_one_line() {
        // Absent, empty, and whitespace are one fault: the scan reads
        // them the way the profile form does, as no name.
        let scan = scan_of(
            "profile-blank-name",
            r#"{ "profiles": [
                { "id": "a", "command": "true" },
                { "id": "b", "name": "", "command": "true" },
                { "id": "c", "name": "   ", "command": "true" },
                { "id": "d", "name": 5, "command": "true" }
            ] }"#,
        );
        assert!(scan.plugins[0].profiles.is_empty());
        assert_eq!(
            scan.logs,
            vec![
                "p: profile 'a' has a blank 'name'; skipping the profile".to_owned(),
                "p: profile 'b' has a blank 'name'; skipping the profile".to_owned(),
                "p: profile 'c' has a blank 'name'; skipping the profile".to_owned(),
                "p: profile 'd' has a 'name' that is not a string; skipping the profile".to_owned(),
            ]
        );
    }

    #[test]
    fn a_profile_command_without_a_program_costs_one_line() {
        let scan = scan_of(
            "profile-no-program",
            r#"{ "profiles": [
                { "id": "a", "name": "a" },
                { "id": "b", "name": "b", "command": "   " },
                { "id": "c", "name": "c", "command": ["ssh", "web"] }
            ] }"#,
        );
        assert!(scan.plugins[0].profiles.is_empty());
        assert_eq!(
            scan.logs,
            vec![
                "p: profile 'a' has a 'command' with no program to run; skipping the profile"
                    .to_owned(),
                "p: profile 'b' has a 'command' with no program to run; skipping the profile"
                    .to_owned(),
                "p: profile 'c' has a 'command' that is not a string; skipping the profile"
                    .to_owned(),
            ]
        );
    }

    #[test]
    fn a_wrong_typed_text_field_costs_its_row_one_line() {
        let scan = scan_of(
            "profile-wrong-text",
            r#"{ "profiles": [
                { "id": "a", "name": "a", "command": "true", "cwd": 5 },
                { "id": "b", "name": "b", "command": "true", "color-scheme": ["Dracula"] },
                { "id": "c", "name": "c", "command": "true", "env": ["TERM=xterm"] },
                { "id": "d", "name": "d", "command": "true", "env": { "TERM": 256 } }
            ] }"#,
        );
        assert!(scan.plugins[0].profiles.is_empty());
        assert_eq!(
            scan.logs,
            vec![
                "p: profile 'a' has a 'cwd' that is not a string; skipping the profile".to_owned(),
                "p: profile 'b' has a 'color-scheme' that is not a string; skipping the profile"
                    .to_owned(),
                "p: profile 'c' has an 'env' that is not an object of strings; skipping the profile"
                    .to_owned(),
                "p: profile 'd' has an 'env' that is not an object of strings; skipping the profile"
                    .to_owned(),
            ]
        );
    }

    #[test]
    fn a_wrong_typed_number_field_costs_its_row_one_line() {
        // Structure only: the field must be a whole number the profile
        // can hold. The band a font size must fall in is a rule about
        // live state, the profile form's planner's own.
        let scan = scan_of(
            "profile-wrong-numbers",
            r#"{ "profiles": [
                { "id": "a", "name": "a", "command": "true", "font-size": "12" },
                { "id": "b", "name": "b", "command": "true", "font-size": 12.5 },
                { "id": "c", "name": "c", "command": "true", "font-size": -1 },
                { "id": "d", "name": "d", "command": "true", "font-size": 70000 },
                { "id": "e", "name": "e", "command": "true", "scrollback-lines": "many" },
                { "id": "f", "name": "f", "command": "true", "scrollback-lines": 1.5 }
            ] }"#,
        );
        assert!(scan.plugins[0].profiles.is_empty());
        assert_eq!(
            scan.logs,
            vec![
                "p: profile 'a' has a 'font-size' that is not a whole number from 0 to 65535; \
                 skipping the profile"
                    .to_owned(),
                "p: profile 'b' has a 'font-size' that is not a whole number from 0 to 65535; \
                 skipping the profile"
                    .to_owned(),
                "p: profile 'c' has a 'font-size' that is not a whole number from 0 to 65535; \
                 skipping the profile"
                    .to_owned(),
                "p: profile 'd' has a 'font-size' that is not a whole number from 0 to 65535; \
                 skipping the profile"
                    .to_owned(),
                "p: profile 'e' has a 'scrollback-lines' that is not a whole number from 0 to \
                 4294967295; skipping the profile"
                    .to_owned(),
                "p: profile 'f' has a 'scrollback-lines' that is not a whole number from 0 to \
                 4294967295; skipping the profile"
                    .to_owned(),
            ]
        );
    }

    #[test]
    fn the_scan_leaves_the_live_state_rules_to_the_form() {
        // The second validation layer is not the scan's: a font size
        // outside the band, a scheme no registry lists, and an env key
        // the form would reject are all well-shaped, so each row stands
        // and is offered — the form's planner refuses it, on the page.
        let scan = scan_of(
            "profile-forms-rules",
            r#"{ "profiles": [
                { "id": "big", "name": "big", "command": "htop", "font-size": 40 },
                { "id": "schemed", "name": "schemed", "command": "htop",
                  "color-scheme": "No such scheme" },
                { "id": "keyed", "name": "keyed", "command": "htop",
                  "env": { "A=B": "x" } },
                { "id": "nameless", "name": "nameless", "command": "htop",
                  "env": { "": "x" } }
            ] }"#,
        );
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        let ids: Vec<&str> = scan.plugins[0]
            .profiles
            .iter()
            .map(|declared| declared.id.as_str())
            .collect();
        assert_eq!(ids, vec!["big", "schemed", "keyed", "nameless"]);
    }

    #[test]
    fn an_unknown_profile_key_logs_once_and_the_row_stands() {
        let scan = scan_of(
            "profile-unknown-key",
            r#"{ "profiles": [ { "id": "web-prod", "name": "web-prod",
                                 "command": "ssh web-prod",
                                 "shell": "zsh", "input-mode": "rich" } ] }"#,
        );
        assert_eq!(the_one_profile(&scan).profile.name, "web-prod");
        assert_eq!(
            scan.logs,
            vec![
                "p: ignoring unknown profile key 'input-mode'".to_owned(),
                "p: ignoring unknown profile key 'shell'".to_owned(),
            ]
        );
    }

    #[test]
    fn a_plugin_with_only_profiles_is_in_the_scan_with_no_settings_rows() {
        let scan = scan_of("profile-only", PROFILES_EXAMPLE);
        let plugin = &scan.plugins[0];
        assert!(plugin.has_manifest);
        assert!(plugin.commands.is_empty());
        assert!(plugin.settings.is_empty());
        assert!(plugin.styles.is_empty());
        assert_eq!(plugin.activation, Activation::Lazy);
        assert_eq!(plugin.profiles.len(), 1);
    }

    #[test]
    fn a_broken_profile_row_costs_its_row_never_a_sibling() {
        let scan = scan_of(
            "profile-siblings",
            r#"{ "commands": [ { "id": "go", "description": "d" } ],
                "profiles": [
                    { "id": "broken", "name": "broken", "command": "  " },
                    { "id": "web-prod", "name": "web-prod", "command": "ssh web-prod" }
                ] }"#,
        );
        let plugin = &scan.plugins[0];
        assert_eq!(
            plugin.commands.len(),
            1,
            "the plugin stands with its command"
        );
        assert_eq!(plugin.profiles.len(), 1, "the good row stands");
        assert_eq!(plugin.profiles[0].id, "web-prod");
        assert_eq!(
            scan.logs,
            vec![
                "p: profile 'broken' has a 'command' with no program to run; skipping the profile"
                    .to_owned()
            ]
        );
    }

    #[test]
    fn a_manifest_without_the_profiles_key_declares_none() {
        let scan = scan_of("profile-none", FULL_MANIFEST);
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        assert!(scan.plugins[0].profiles.is_empty());
    }

    // --- the offer rows (profile-contrib PR2) ---

    /// A user's profile as the page reads it: a name and a command.
    fn user_profile(name: &str, command: &str) -> Profile {
        Profile {
            name: name.to_owned(),
            command: command.to_owned(),
            cwd: None,
            color_scheme: None,
            env: None,
            font_size: None,
            scrollback_lines: None,
            input_mode: None,
            plugins: None,
            font_name: None,
            opacity: None,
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
        }
    }

    /// The offers of one plugins dir built from `(id, manifest)`
    /// pairs, read against the user's `profiles`.
    fn offers_of(tag: &str, manifests: &[(&str, &str)], profiles: &[Profile]) -> Vec<ProfileOffer> {
        let dir = TempDir::new(tag);
        for (id, manifest) in manifests {
            let plugin = dir.plugin(id);
            fs::write(plugin.join(MANIFEST_FILE_NAME), manifest).expect("write manifest");
        }
        let scan = scan(&dir.0);
        profile_offers(&scan.plugins, profiles, None, &[])
    }

    #[test]
    fn offers_run_in_dir_order_then_declaration_order() {
        // One row per declared profile, dir order then declaration
        // order; a plugin declaring none contributes nothing. Each row
        // names its plugin by id and by display name (the manifest's
        // "name" over the dir id) and carries its declaration whole.
        let offers = offers_of(
            "offers-order",
            &[
                (
                    "zeta",
                    r#"{ "name": "Zeta helpers", "profiles": [
                        { "id": "z1", "name": "z1", "command": "z1" },
                        { "id": "z2", "name": "z2", "command": "z2" }
                    ] }"#,
                ),
                (
                    "alpha",
                    r#"{ "profiles": [ { "id": "a1", "name": "a1", "command": "a1" } ] }"#,
                ),
                (
                    "mid",
                    r#"{ "commands": [ { "id": "go", "description": "d" } ] }"#,
                ),
            ],
            &[],
        );
        let rows: Vec<(&str, &str, &str)> = offers
            .iter()
            .map(|offer| {
                (
                    offer.plugin_id.as_str(),
                    offer.display_name.as_str(),
                    offer.declared.id.as_str(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            vec![
                ("alpha", "alpha", "a1"),
                ("zeta", "Zeta helpers", "z1"),
                ("zeta", "Zeta helpers", "z2"),
            ]
        );
        assert_eq!(
            offers[2].declared,
            DeclaredProfile {
                id: "z2".to_owned(),
                profile: user_profile("z2", "z2"),
            }
        );
        assert!(
            offers
                .iter()
                .all(|offer| offer.status == OfferStatus::Addable)
        );
    }

    #[test]
    fn each_status_arises_by_construction_against_the_users_profiles() {
        // No profile has the name: Addable. One has it and equals the
        // declaration: Added. One has it and differs: UpdateAvailable,
        // never a refusal. The form's planner rejecting the
        // declaration: Refused, in the form's own copy — the text the
        // card will show.
        let offers = offers_of(
            "offers-statuses",
            &[(
                "ops",
                r#"{ "profiles": [
                    { "id": "fresh", "name": "fresh", "command": "htop" },
                    { "id": "same", "name": "same", "command": "htop" },
                    { "id": "drifted", "name": "drifted", "command": "htop new" },
                    { "id": "schemed", "name": "schemed", "command": "htop",
                      "color-scheme": "No such scheme" },
                    { "id": "big", "name": "big", "command": "htop", "font-size": 40 }
                ] }"#,
            )],
            &[
                user_profile("same", "htop"),
                user_profile("drifted", "htop old"),
            ],
        );
        let statuses: Vec<(&str, &OfferStatus)> = offers
            .iter()
            .map(|offer| (offer.declared.id.as_str(), &offer.status))
            .collect();
        assert_eq!(
            statuses,
            vec![
                ("fresh", &OfferStatus::Addable),
                ("same", &OfferStatus::Added),
                ("drifted", &OfferStatus::UpdateAvailable),
                (
                    "schemed",
                    &OfferStatus::Refused("Not one of the built-in schemes".to_owned())
                ),
                (
                    "big",
                    &OfferStatus::Refused("Font size must be between 6 and 32".to_owned())
                ),
            ]
        );
    }

    #[test]
    fn a_refusal_carries_the_first_error_in_form_order() {
        // A declaration tripping two rules costs the first, where the
        // form lists its fields: the scheme before the font size.
        let offers = offers_of(
            "offers-two-faults",
            &[(
                "ops",
                r#"{ "profiles": [ { "id": "both", "name": "both", "command": "htop",
                                     "color-scheme": "No such scheme", "font-size": 40 } ] }"#,
            )],
            &[],
        );
        assert_eq!(
            offers[0].status,
            OfferStatus::Refused("Not one of the built-in schemes".to_owned())
        );
    }

    // --- the row source carries the offers (profile-contrib PR3) ---

    /// A plugin declaring the profiles `offers` — `(id, name, command)`
    /// triples — and no settings rows.
    fn plugin_offering(
        id: &str,
        name: Option<&str>,
        offers: &[(&str, &str, &str)],
    ) -> ScannedPlugin {
        ScannedPlugin {
            id: id.to_owned(),
            display_name: name.map(std::borrow::ToOwned::to_owned),
            has_script: false,
            has_manifest: true,
            activation: Activation::Lazy,
            commands: Vec::new(),
            settings: Vec::new(),
            styles: Vec::new(),
            profiles: offers
                .iter()
                .map(|(id, name, command)| DeclaredProfile {
                    id: (*id).to_owned(),
                    profile: user_profile(name, command),
                })
                .collect(),
            bands: Vec::new(),
            panels: Vec::new(),
            menu: Vec::new(),
            tab_menu: Vec::new(),
            permissions: Vec::new(),
            embedded: false,
        }
    }

    #[test]
    fn the_row_source_carries_each_plugins_offers_in_declaration_order() {
        // A plugin may declare both: its group holds its rows and its
        // offers side by side, offers in declaration order.
        let both = {
            let mut plugin = plugin_with_row(
                "both",
                Some("Both helpers"),
                "enabled",
                SettingKind::Boolean { default: false },
            );
            plugin.profiles = vec![DeclaredProfile {
                id: "web-prod".to_owned(),
                profile: user_profile("web-prod", "ssh web-prod"),
            }];
            plugin
        };
        let offering = plugin_offering(
            "ops",
            Some("Ops helpers"),
            &[
                ("web-prod", "web-prod", "ssh web-prod"),
                ("db", "db", "psql"),
            ],
        );
        let rows_only = plugin_with_row(
            "loud",
            None,
            "enabled",
            SettingKind::Boolean { default: false },
        );
        let groups = settings_rows(
            &[both, offering, rows_only],
            &StoreValues::new(),
            &[],
            None,
            &[],
        );
        let ids: Vec<(&str, usize, usize)> = groups
            .iter()
            .map(|group| (group.id.as_str(), group.rows.len(), group.profiles.len()))
            .collect();
        assert_eq!(ids, vec![("both", 1, 1), ("ops", 0, 2), ("loud", 1, 0)]);
        let offered: Vec<&str> = groups[1]
            .profiles
            .iter()
            .map(|offer| offer.declared.id.as_str())
            .collect();
        assert_eq!(offered, vec!["web-prod", "db"]);
        assert_eq!(groups[1].profiles[1].plugin_id, "ops");
        assert_eq!(groups[1].profiles[1].display_name, "Ops helpers");
    }

    #[test]
    fn the_row_source_includes_a_plugin_that_only_offers() {
        // The spec's assumption 8: a plugin with offers and no
        // settings rows still gets a card.
        let offering = plugin_offering("ops", None, &[("web-prod", "web-prod", "ssh web-prod")]);
        let groups = settings_rows(
            std::slice::from_ref(&offering),
            &StoreValues::new(),
            &[],
            None,
            &[],
        );
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].display_name, "ops");
        assert!(groups[0].rows.is_empty());
        assert_eq!(groups[0].profiles.len(), 1);
    }

    #[test]
    fn the_row_source_reads_each_offers_status_against_the_users_profiles() {
        // The page's statuses are live: the same scan reads Addable
        // against an empty list and Added against the profile.
        let offering = plugin_offering(
            "ops",
            None,
            &[("fresh", "fresh", "htop"), ("same", "same", "htop")],
        );
        let statuses = |profiles: &[Profile]| -> Vec<OfferStatus> {
            settings_rows(
                std::slice::from_ref(&offering),
                &StoreValues::new(),
                profiles,
                None,
                &[],
            )[0]
            .profiles
            .iter()
            .map(|offer| offer.status.clone())
            .collect()
        };
        assert_eq!(
            statuses(&[]),
            vec![OfferStatus::Addable, OfferStatus::Addable]
        );
        assert_eq!(
            statuses(&[user_profile("same", "htop")]),
            vec![OfferStatus::Addable, OfferStatus::Added]
        );
    }

    // --- the accept gesture's plan (profile-contrib PR3) ---

    /// The profile the docs' example offer adds: every declared field,
    /// and nothing the declaration did not carry.
    fn example_profile() -> Profile {
        Profile {
            env: Some(BTreeMap::from([(
                "TERM".to_owned(),
                "xterm-256color".to_owned(),
            )])),
            ..user_profile("web-prod", "ssh web-prod")
        }
    }

    /// The owner's walk fixture on disk (profile-contrib PR-C): one
    /// plugin dir carrying the spec's example manifest beside a
    /// `plugin.lua` with a single print. The dir lives as long as the
    /// returned `TempDir`.
    fn walk_fixture(tag: &str) -> TempDir {
        let dir = TempDir::new(tag);
        let plugin = dir.plugin("ops");
        fs::write(plugin.join(MANIFEST_FILE_NAME), PROFILES_EXAMPLE).expect("the example manifest");
        fs::write(plugin.join(SCRIPT_FILE_NAME), "print('hi')").expect("the walk's script");
        dir
    }

    #[test]
    fn an_accept_plan_rereads_the_offer_from_the_live_scan_by_its_ids() {
        // The click trusts nothing a card showed when it rendered: the
        // offer is looked up again in the scan the shell holds, by the
        // plugin's id and its own, and planned against the live list.
        let manifests = scan(&walk_fixture("offer-plan-ids").0).plugins;
        let (declared, plan) =
            offer_plan(&manifests, "ops", "web-prod", &[], None, &[]).expect("the example offer");
        assert_eq!(declared.id, "web-prod");
        assert_eq!(
            plan,
            ProfileSavePlan::Write {
                profiles: vec![example_profile()],
                default_after_rename: None,
            }
        );
        assert_eq!(
            offer_plan(&manifests, "ops", "ghost", &[], None, &[]),
            None,
            "an offer the plugin no longer declares"
        );
        assert_eq!(
            offer_plan(&manifests, "nobody", "web-prod", &[], None, &[]),
            None,
            "a plugin the scan no longer holds"
        );
    }

    #[test]
    fn the_walk_fixtures_add_lands_where_the_next_launch_reads_it_and_a_second_click_plans_no_write()
     {
        // The walk's rows 1 and 2 as a headless test reaches them, over
        // the real section writer: nothing is the user's before the
        // click; Add's plan lands the declared profile on the profile
        // file and the next load reads it; the same click against the
        // list it wrote plans nothing.
        let dir = walk_fixture("offer-walk-add");
        let store = dir.0.join("store");
        assert!(
            !store
                .join(crate::core::config::store::PROFILES_FILE)
                .exists(),
            "nothing is the user's before the click"
        );
        let manifests = scan(&dir.0).plugins;
        let (_, plan) =
            offer_plan(&manifests, "ops", "web-prod", &[], None, &[]).expect("the example offer");
        let ProfileSavePlan::Write {
            profiles: written, ..
        } = plan
        else {
            panic!("an addable offer plans a write");
        };
        crate::core::settings::ProfileWrite::Profiles(written)
            .persist(&store, &crate::core::config::DropTermConfig::default())
            .expect("the add lands");
        let added = crate::core::config::DropTermConfig::load_from(&store);
        assert_eq!(added.profiles, vec![example_profile()]);

        // The click's echo hands the reloaded list back; the same click
        // is the second one.
        assert_eq!(
            offer_plan(
                &manifests,
                "ops",
                "web-prod",
                &added.profiles,
                added.default_profile.as_deref(),
                &[],
            )
            .map(|(_, plan)| plan),
            Some(ProfileSavePlan::Unchanged)
        );
    }

    #[test]
    fn the_walk_fixtures_update_replaces_the_copy_in_place_and_leaves_the_default_alone() {
        // The walk's row 3 as a headless test reaches it: the plugin
        // changes the command it declares, the rescan sees it, and the
        // update lands in place — its neighbor and the default naming
        // the profile untouched.
        let dir = walk_fixture("offer-walk-update");
        let store = dir.0.join("store");
        let neighbor = user_profile("top", "htop");
        // The user's list as row 2 leaves it, plus a neighbor and a default.
        crate::core::settings::ProfileWrite::Profiles(vec![neighbor.clone(), example_profile()])
            .persist(&store, &crate::core::config::DropTermConfig::default())
            .expect("the user's list");
        crate::core::settings::ProfileWrite::DefaultProfile(Some("web-prod".to_owned()))
            .persist(&store, &crate::core::config::DropTermConfig::default())
            .expect("the user's default");
        let theirs = crate::core::config::DropTermConfig::load_from(&store);

        fs::write(
            dir.0.join("ops").join(MANIFEST_FILE_NAME),
            PROFILES_EXAMPLE.replace(
                "\"command\": \"ssh web-prod\"",
                "\"command\": \"ssh web-prod-2\"",
            ),
        )
        .expect("the changed manifest");
        let rescanned = scan(&dir.0).plugins;
        let plan = offer_plan(
            &rescanned,
            "ops",
            "web-prod",
            &theirs.profiles,
            theirs.default_profile.as_deref(),
            &[],
        )
        .map(|(_, plan)| plan)
        .expect("the changed offer still stands");
        let ProfileSavePlan::Write {
            profiles: updated,
            default_after_rename,
        } = plan
        else {
            panic!("a changed declaration plans an update, got {plan:?}");
        };
        assert_eq!(default_after_rename, None, "the name did not change");
        crate::core::settings::ProfileWrite::Profiles(updated)
            .persist(&store, &theirs)
            .expect("the update lands");

        let reloaded = crate::core::config::DropTermConfig::load_from(&store);
        assert_eq!(reloaded.profiles.len(), 2);
        assert_eq!(reloaded.profiles[0], neighbor);
        assert_eq!(reloaded.profiles[1].command, "ssh web-prod-2");
        assert_eq!(
            reloaded.default_profile,
            Some("web-prod".to_owned()),
            "the default that names the profile is not rewritten"
        );
    }

    #[test]
    fn a_refused_offer_plans_no_write() {
        let dir = TempDir::new("offer-plan-refused");
        let plugin = dir.plugin("ops");
        fs::write(
            plugin.join(MANIFEST_FILE_NAME),
            r#"{ "profiles": [ { "id": "web-prod", "name": "web-prod",
                "command": "ssh web-prod", "font-size": 40 } ] }"#,
        )
        .expect("the refusing manifest");
        let manifests = scan(&dir.0).plugins;
        assert_eq!(
            offer_plan(&manifests, "ops", "web-prod", &[], None, &[]).map(|(_, plan)| plan),
            Some(ProfileSavePlan::Invalid {
                errors: vec![(
                    crate::core::settings::ProfileField::FontSize,
                    crate::core::settings::ProfileFieldError::FontOutOfRange
                )],
            })
        );
    }

    // --- the docs pins (profile-contrib PR4) ---

    fn plugins_doc() -> String {
        fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../docs/docs/plugin-manifest.md"
        ))
        .expect("plugin-manifest.md is in-tree")
    }

    /// The Profiles subsection of docs/docs/plugin-manifest.md.
    fn profiles_doc_section() -> String {
        let doc = plugins_doc();
        doc[doc.find("### Profiles").expect("the Profiles subsection")..].to_owned()
    }

    /// The data rows of the markdown table whose header line starts
    /// with `header` in `section`: each cell trimmed, the header row
    /// and its rule skipped.
    fn doc_table(section: &str, header: &str) -> Vec<Vec<String>> {
        let table = &section[section.find(header).expect("the table's header")..];
        let table = &table[..table.find("\n\n").unwrap_or(table.len())];
        table
            .lines()
            .skip(2)
            .map(|line| {
                line.trim()
                    .trim_matches('|')
                    .split('|')
                    .map(|cell| cell.trim().to_owned())
                    .collect()
            })
            .collect()
    }

    /// The text between a cell's backticks.
    fn backticked(cell: &str) -> &str {
        cell.strip_prefix('`')
            .and_then(|rest| rest.strip_suffix('`'))
            .expect("a backticked cell")
    }

    #[test]
    fn the_docs_carry_the_profiles_example_verbatim() {
        // The spec's example is the docs' example, byte for byte: what
        // the scan pin parses is what a plugin author copies.
        assert!(
            plugins_doc().contains(PROFILES_EXAMPLE),
            "docs/docs/plugin-manifest.md's Profiles example must carry the spec's JSON verbatim"
        );
    }

    #[test]
    fn every_key_in_the_docs_profiles_table_is_one_the_scan_reads() {
        // The key table is an author's whole vocabulary. Every key it
        // lists is one the scan reads - set to a wrong type in an
        // otherwise sound row, it costs the row its structural line,
        // never the "unknown key" line an ignored key would draw - and
        // it is the whole vocabulary: eight keys, no more.
        let keys: Vec<String> = doc_table(&profiles_doc_section(), "| Key |")
            .iter()
            .map(|row| backticked(&row[0]).to_owned())
            .collect();
        assert_eq!(keys.len(), 8, "the keys the scan reads: {keys:?}");
        for key in &keys {
            let manifest = format!(
                r#"{{ "profiles": [ {{ "id": "a", "name": "a", "command": "true", "{key}": [] }} ] }}"#
            );
            let scan = scan_of("docs-key-read", &manifest);
            assert!(
                !scan
                    .logs
                    .iter()
                    .any(|line| line.contains("ignoring unknown profile key")),
                "the table lists '{key}' but the scan does not read it: {:?}",
                scan.logs
            );
        }
    }

    // --- declared bands: the `bands` key and its scan (panel-bands, PB2) ---

    /// The one declared band a scan holds — for the pins whose
    /// manifest declares exactly one row.
    fn the_one_band(scan: &PluginScan) -> &DeclaredBand {
        assert_eq!(scan.plugins.len(), 1, "{:?}", scan.plugins);
        assert_eq!(
            scan.plugins[0].bands.len(),
            1,
            "{:?}",
            scan.plugins[0].bands
        );
        &scan.plugins[0].bands[0]
    }

    #[test]
    fn a_declared_band_scans_with_its_edge_and_an_absent_edge_is_free() {
        // The three ways a manifest leaves the edge unset — an absent
        // key, an explicit `null`, the `free` word — all read `free`.
        let scan = scan_of(
            "bands-good",
            r#"{ "bands": [
                { "id": "build", "edge": "top" },
                { "id": "logs", "edge": "bottom" },
                { "id": "chips" },
                { "id": "misc", "edge": null },
                { "id": "side", "edge": "free" }
            ] }"#,
        );
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        assert_eq!(
            scan.plugins[0].bands,
            vec![
                DeclaredBand {
                    id: "build".to_owned(),
                    edge: DeclaredEdge::Top,
                },
                DeclaredBand {
                    id: "logs".to_owned(),
                    edge: DeclaredEdge::Bottom,
                },
                DeclaredBand {
                    id: "chips".to_owned(),
                    edge: DeclaredEdge::Free,
                },
                DeclaredBand {
                    id: "misc".to_owned(),
                    edge: DeclaredEdge::Free,
                },
                DeclaredBand {
                    id: "side".to_owned(),
                    edge: DeclaredEdge::Free,
                },
            ],
            "in declaration order"
        );
    }

    #[test]
    fn a_manifest_without_the_bands_key_declares_none() {
        let scan = scan_of("bands-absent", r#"{ "name": "No bands" }"#);
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        assert!(scan.plugins[0].bands.is_empty());
    }

    #[test]
    fn each_bad_band_row_costs_one_line_in_row_order() {
        // One row per fault. A row refused for its own fault never
        // reserves its id, so the `build` after the bad edge stands,
        // and the one after that is the duplicate.
        let scan = scan_of(
            "bands-faults",
            r#"{ "bands": [
                { "edge": "top" },
                { "id": 7, "edge": "top" },
                { "id": "Web Prod", "edge": "top" },
                { "id": "", "edge": "top" },
                { "id": "build", "edge": "left" },
                { "id": "build", "edge": 3 },
                { "id": "build", "edge": "top" },
                { "id": "build", "edge": "top" }
            ] }"#,
        );
        assert_eq!(the_one_band(&scan).edge, DeclaredEdge::Top);
        assert_eq!(
            scan.logs,
            vec![
                "p: a declared band is missing its 'id'; skipping the band".to_owned(),
                "p: a declared band has an 'id' that is not a string; skipping the band".to_owned(),
                "p: band 'Web Prod' has an id that would not register: names are \
                 lowercase slugs (letters, digits, hyphens) up to 64 characters; \
                 skipping the band"
                    .to_owned(),
                "p: band '' has an id that would not register: names are lowercase \
                 slugs (letters, digits, hyphens) up to 64 characters; skipping the band"
                    .to_owned(),
                "p: band 'build' has an 'edge' that is not 'top', 'bottom', or 'free'; \
                 skipping the band"
                    .to_owned(),
                "p: band 'build' has an 'edge' that is not 'top', 'bottom', or 'free'; \
                 skipping the band"
                    .to_owned(),
                "p: band 'build' declared twice; keeping the first".to_owned(),
            ]
        );
    }

    #[test]
    fn a_manifest_band_named_tab_strip_is_refused_and_its_siblings_stand() {
        // `tab-strip` is the shell's own band: a manifest may not
        // declare it, and the refusal is the row's alone.
        let scan = scan_of(
            "bands-tab-strip",
            r#"{ "bands": [ { "id": "tab-strip", "edge": "top" }, { "id": "build" } ] }"#,
        );
        assert_eq!(the_one_band(&scan).id, "build");
        assert_eq!(
            scan.logs,
            vec!["p: band 'tab-strip' is the shell's own id; skipping the band".to_owned()]
        );
    }

    #[test]
    fn a_bands_key_that_is_not_an_array_costs_one_line_and_the_plugin_stands() {
        for bad in [
            r#"{ "bands": { "id": "build" } }"#,
            r#"{ "bands": "build" }"#,
        ] {
            let scan = scan_of("bands-not-array", bad);
            assert_eq!(scan.plugins.len(), 1, "for {bad}: {:?}", scan.plugins);
            assert!(scan.plugins[0].bands.is_empty(), "for {bad}");
            assert_eq!(
                scan.logs,
                vec!["p: ignoring the 'bands' key: it is not an array".to_owned()],
                "for {bad}"
            );
        }
    }

    #[test]
    fn a_band_row_that_is_not_an_object_costs_its_row() {
        let scan = scan_of(
            "bands-not-object",
            r#"{ "bands": [ "build", { "id": "logs" } ] }"#,
        );
        assert_eq!(the_one_band(&scan).id, "logs");
        assert_eq!(
            scan.logs,
            vec!["p: a declared band is not an object; skipping the band".to_owned()]
        );
    }

    #[test]
    fn an_unknown_band_key_logs_once_and_the_row_stands() {
        // The manifest's rule: an unknown key is logged and ignored.
        let scan = scan_of(
            "bands-unknown-key",
            r#"{ "bands": [ { "id": "build", "edge": "top", "colour": "red" } ] }"#,
        );
        assert_eq!(the_one_band(&scan).edge, DeclaredEdge::Top);
        assert_eq!(
            scan.logs,
            vec!["p: ignoring unknown band key 'colour'".to_owned()]
        );
    }

    // --- declared panels: the `panels` key and its scan (panel-float, PF1) ---

    /// The one declared panel a scan holds — for the pins whose
    /// manifest declares exactly one row.
    fn the_one_panel(scan: &PluginScan) -> &DeclaredPanel {
        assert_eq!(scan.plugins.len(), 1, "{:?}", scan.plugins);
        assert_eq!(
            scan.plugins[0].panels.len(),
            1,
            "{:?}",
            scan.plugins[0].panels
        );
        &scan.plugins[0].panels[0]
    }

    #[test]
    fn a_declared_panel_scans_with_its_title_and_its_act_and_an_absent_act_is_reveal() {
        // The three ways a manifest leaves the act unset — an absent
        // key, an explicit `null` — both read `reveal`, the default.
        let scan = scan_of(
            "panels-good",
            r#"{ "panels": [
                { "id": "review", "title": "Review", "on_summon": "float" },
                { "id": "inbox", "title": "Inbox" },
                { "id": "notes", "title": "Notes", "on_summon": "reveal" },
                { "id": "trace", "title": "Trace", "on_summon": null }
            ] }"#,
        );
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        assert_eq!(
            scan.plugins[0].panels,
            vec![
                DeclaredPanel {
                    id: "review".to_owned(),
                    title: "Review".to_owned(),
                    on_summon: SummonAct::Float,
                },
                DeclaredPanel {
                    id: "inbox".to_owned(),
                    title: "Inbox".to_owned(),
                    on_summon: SummonAct::Reveal,
                },
                DeclaredPanel {
                    id: "notes".to_owned(),
                    title: "Notes".to_owned(),
                    on_summon: SummonAct::Reveal,
                },
                DeclaredPanel {
                    id: "trace".to_owned(),
                    title: "Trace".to_owned(),
                    on_summon: SummonAct::Reveal,
                },
            ],
            "in declaration order"
        );
    }

    #[test]
    fn a_manifest_without_the_panels_key_declares_none() {
        let scan = scan_of("panels-absent", r#"{ "name": "No panels" }"#);
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        assert!(scan.plugins[0].panels.is_empty());
    }

    #[test]
    fn a_panel_may_stand_under_its_own_plugins_id() {
        // The id space is flat: a plugin that declares a Panel under
        // its own id customizes its auto-Panel, at no line.
        let scan = scan_of(
            "panels-own-id",
            r#"{ "panels": [ { "id": "p", "title": "Tools", "on_summon": "float" } ] }"#,
        );
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        assert_eq!(the_one_panel(&scan).id, "p");
        assert_eq!(the_one_panel(&scan).on_summon, SummonAct::Float);
    }

    #[test]
    fn each_bad_panel_row_costs_one_line_in_row_order() {
        // One row per fault, the first fault of the row's known keys.
        // A row refused for its own fault never reserves its id, so
        // the `build` after the bad act stands, and the one after
        // that is the duplicate.
        let scan = scan_of(
            "panels-faults",
            r#"{ "panels": [
                { "title": "Nameless" },
                { "id": 7, "title": "Numbered" },
                { "id": "Web Prod", "title": "Spaced" },
                { "id": "", "title": "Blank" },
                { "id": "orphan" },
                { "id": "numbered", "title": 7 },
                { "id": "untitled", "title": "" },
                { "id": "padded", "title": "   " },
                { "id": "build", "title": "Build", "on_summon": "hide" },
                { "id": "build", "title": "Build", "on_summon": 3 },
                { "id": "build", "title": "Build", "on_summon": "float" },
                { "id": "build", "title": "Build", "on_summon": "reveal" }
            ] }"#,
        );
        assert_eq!(the_one_panel(&scan).on_summon, SummonAct::Float);
        assert_eq!(
            scan.logs,
            vec![
                "p: a declared panel is missing its 'id'; skipping the panel".to_owned(),
                "p: a declared panel has an 'id' that is not a string; skipping the panel"
                    .to_owned(),
                "p: panel 'Web Prod' has an id that would not register: names are \
                 lowercase slugs (letters, digits, hyphens) up to 64 characters; \
                 skipping the panel"
                    .to_owned(),
                "p: panel '' has an id that would not register: names are lowercase \
                 slugs (letters, digits, hyphens) up to 64 characters; skipping the panel"
                    .to_owned(),
                "p: panel 'orphan' is missing its 'title'; skipping the panel".to_owned(),
                "p: panel 'numbered' is missing its 'title'; skipping the panel".to_owned(),
                "p: panel 'untitled' has an empty 'title'; skipping the panel".to_owned(),
                "p: panel 'padded' has an empty 'title'; skipping the panel".to_owned(),
                "p: panel 'build' has an 'on_summon' that is not 'reveal' or 'float'; \
                 skipping the panel"
                    .to_owned(),
                "p: panel 'build' has an 'on_summon' that is not 'reveal' or 'float'; \
                 skipping the panel"
                    .to_owned(),
                "p: panel 'build' declared twice; keeping the first".to_owned(),
            ]
        );
    }

    #[test]
    fn a_panels_key_that_is_not_an_array_costs_one_line_and_the_plugin_stands() {
        for bad in [
            r#"{ "panels": { "id": "review", "title": "Review" } }"#,
            r#"{ "panels": "review" }"#,
        ] {
            let scan = scan_of("panels-not-array", bad);
            assert_eq!(scan.plugins.len(), 1, "for {bad}: {:?}", scan.plugins);
            assert!(scan.plugins[0].panels.is_empty(), "for {bad}");
            assert_eq!(
                scan.logs,
                vec!["p: ignoring the 'panels' key: it is not an array".to_owned()],
                "for {bad}"
            );
        }
    }

    #[test]
    fn a_panel_row_that_is_not_an_object_costs_its_row() {
        let scan = scan_of(
            "panels-not-object",
            r#"{ "panels": [ "review", { "id": "inbox", "title": "Inbox" } ] }"#,
        );
        assert_eq!(the_one_panel(&scan).id, "inbox");
        assert_eq!(
            scan.logs,
            vec!["p: a declared panel is not an object; skipping the panel".to_owned()]
        );
    }

    #[test]
    fn an_unknown_panel_key_logs_once_and_the_row_stands() {
        // The manifest's rule: an unknown key is logged and ignored,
        // so a later host may add a field without breaking this one.
        let scan = scan_of(
            "panels-unknown-key",
            r#"{ "panels": [
                { "id": "review", "title": "Review", "window": true, "colour": "red" }
            ] }"#,
        );
        assert_eq!(the_one_panel(&scan).id, "review");
        assert_eq!(
            scan.logs,
            vec![
                "p: ignoring unknown panel key 'colour'".to_owned(),
                "p: ignoring unknown panel key 'window'".to_owned(),
            ],
            "the keys in the map's order"
        );
    }
    // --- declared menu rows: the `menu` key and its scan
    // (context-menu-rows, CM1) ---

    /// The spec's example manifest, verbatim (the Objective's; from
    /// CM5 on docs/docs/plugin-manifest.md's "Menu rows" carries the same text): one
    /// plugin putting one declared command on the menu.
    const MENU_EXAMPLE: &str = r#"{
  "name": "Case helpers",
  "commands": [
    { "id": "upper", "description": "Paste the selection in upper case" }
  ],
  "menu": [
    { "label": "Upper case", "command": "upper", "when": "selection" }
  ]
}"#;

    /// The scan's fault table, the rows that skip one entry for one
    /// fault of its own keys: each a whole `menu` array over a manifest
    /// declaring `upper` and `lower`, and the line it costs (after
    /// `p: `). The repeat row and the unknown-key row ride the pins
    /// that own their rules.
    const MENU_ROW_FAULTS: [(&str, &str); 8] = [
        (
            r#"[{ "command": "upper" }]"#,
            "a menu row is missing its 'label'; skipping the row",
        ),
        (
            r#"[{ "label": 5, "command": "upper" }]"#,
            "a menu row has a 'label' that is not a string; skipping the row",
        ),
        (
            r#"[{ "label": "  ", "command": "upper" }]"#,
            "a menu row has a blank 'label'; skipping the row",
        ),
        (
            r#"[{ "label": "Upper" }]"#,
            "menu row 'Upper' is missing its 'command'; skipping the row",
        ),
        (
            r#"[{ "label": "Upper", "command": 7 }]"#,
            "menu row 'Upper' has a 'command' that is not a string; skipping the row",
        ),
        (
            r#"[{ "label": "Upper", "command": "nope" }]"#,
            "menu row 'Upper' names command 'nope' the manifest does not declare; \
             skipping the row",
        ),
        (
            r#"[{ "label": "Upper", "command": "upper", "when": "selction" }]"#,
            "menu row 'Upper' has a 'when' that is not 'selection' or 'word'; \
             skipping the row",
        ),
        (
            r#"[{ "label": "Upper", "command": "upper", "when": 1 }]"#,
            "menu row 'Upper' has a 'when' that is not 'selection' or 'word'; \
             skipping the row",
        ),
    ];

    /// A plugin dir `p` declaring the commands `upper` and `lower`
    /// and the `menu` array `menu`, scanned.
    fn menu_scan(tag: &str, menu: &str) -> PluginScan {
        let manifest = format!(
            r#"{{ "commands": [
                {{ "id": "upper", "description": "Up" }},
                {{ "id": "lower", "description": "Down" }}
            ], "menu": {menu} }}"#
        );
        scan_of(tag, &manifest)
    }

    /// The `(label, command)` of every menu row a scan holds, plugin
    /// by plugin, in declaration order.
    fn menu_addresses(scan: &PluginScan) -> Vec<(&str, &str)> {
        scan.plugins
            .iter()
            .flat_map(|plugin| plugin.menu.iter())
            .map(|row| (row.label.as_str(), row.command.as_str()))
            .collect()
    }

    #[test]
    fn the_specs_example_parses_into_its_menu_rows() {
        // The spec's example is what a plugin author copies: it scans
        // into its one row with no line, and the commands still read.
        let scan = scan_of("menu-example", MENU_EXAMPLE);
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        let plugin = &scan.plugins[0];
        assert_eq!(plugin.display_name.as_deref(), Some("Case helpers"));
        assert_eq!(
            plugin.commands,
            vec![DeclaredCommand {
                id: "upper".to_owned(),
                description: "Paste the selection in upper case".to_owned(),
            }]
        );
        assert_eq!(
            plugin.menu,
            vec![DeclaredMenuRow {
                label: "Upper case".to_owned(),
                command: "upper".to_owned(),
                condition: MenuWhen::Selection,
            }]
        );
    }

    #[test]
    fn a_menu_row_fault_costs_exactly_one_line_and_its_row() {
        // One entry, one fault: each costs exactly its line, and the
        // plugin stands with no row.
        for (menu, line) in MENU_ROW_FAULTS {
            let scan = menu_scan("menu-fault", menu);
            assert_eq!(scan.logs, vec![format!("p: {line}")], "for {menu}");
            assert_eq!(scan.plugins.len(), 1, "the plugin stands for {menu}");
            assert!(scan.plugins[0].menu.is_empty(), "for {menu}");
        }
        // Several faults on one row cost the first line only, in the
        // table's order: a label's fault before a command's.
        for (menu, line) in [
            (
                r#"[{ "command": 7 }]"#,
                "a menu row is missing its 'label'; skipping the row",
            ),
            (
                r#"[{ "label": 5, "command": 7 }]"#,
                "a menu row has a 'label' that is not a string; skipping the row",
            ),
            (
                r#"[{ "label": "  ", "command": "nope" }]"#,
                "a menu row has a blank 'label'; skipping the row",
            ),
        ] {
            let scan = menu_scan("menu-faults-first", menu);
            assert_eq!(scan.logs, vec![format!("p: {line}")], "for {menu}");
            assert!(scan.plugins[0].menu.is_empty(), "for {menu}");
        }
        // A row refused for its own fault reserves nothing: the same
        // command on the row after it stands.
        let scan = menu_scan(
            "menu-fault-reserves-nothing",
            r#"[{ "label": "Bad", "command": "upper", "when": "selction" },
                { "label": "Good", "command": "upper" }]"#,
        );
        assert_eq!(
            scan.logs,
            vec![
                "p: menu row 'Bad' has a 'when' that is not 'selection' or 'word'; \
                 skipping the row"
                    .to_owned()
            ]
        );
        assert_eq!(menu_addresses(&scan), [("Good", "upper")]);
    }

    #[test]
    fn a_menu_row_with_several_faults_costs_the_first_line_only() {
        // Two rows of one plugin may not share a command: the later row
        // costs its line and the first stands. A row that repeats a
        // command and carries a bad `when` costs the repeat line alone,
        // since the table lists the repeat before the `when` faults.
        let repeat = "menu row 'Again' repeats command 'upper'; skipping the row";
        for again in [
            r#"{ "label": "Again", "command": "upper" }"#,
            r#"{ "label": "Again", "command": "upper", "when": "selction" }"#,
            r#"{ "label": "Again", "command": "upper", "when": 1 }"#,
        ] {
            let menu = format!(r#"[{{ "label": "Upper", "command": "upper" }}, {again}]"#);
            let scan = menu_scan("menu-repeat", &menu);
            assert_eq!(scan.logs, vec![format!("p: {repeat}")], "for {menu}");
            assert_eq!(menu_addresses(&scan), [("Upper", "upper")], "for {menu}");
        }
    }

    #[test]
    fn an_unknown_menu_row_key_is_one_line_and_the_row_stands() {
        // The manifest's rule: an unknown key is logged and ignored.
        let scan = menu_scan(
            "menu-unknown-key",
            r#"[{ "label": "Upper", "command": "upper", "icon": "x" }]"#,
        );
        assert_eq!(
            scan.logs,
            vec!["p: ignoring unknown menu-row key 'icon'".to_owned()]
        );
        assert_eq!(menu_addresses(&scan), [("Upper", "upper")]);
    }

    #[test]
    fn a_menu_that_is_not_an_array_skips_the_plugin_with_one_line() {
        // A structural fault of the key is the manifest's, as every
        // key's is: the parse fails, the plugin is skipped, and the one
        // line is the parse's own.
        for bad in [
            r#"{ "menu": [ "upper" ] }"#,
            r#"{ "menu": {} }"#,
            r#"{ "menu": "upper" }"#,
        ] {
            let scan = scan_of("menu-not-array", bad);
            assert!(scan.plugins.is_empty(), "for {bad}: {:?}", scan.plugins);
            assert_eq!(scan.logs.len(), 1, "for {bad}: {:?}", scan.logs);
            assert!(
                scan.logs[0].starts_with("skipped p: plugin.json: "),
                "for {bad}: {:?}",
                scan.logs[0]
            );
        }
    }

    #[test]
    fn a_manifest_without_the_menu_key_declares_none() {
        // A plugin written before this module scans as it did: no
        // line, no row, with or without the manifest's other keys.
        for manifest in [r#"{ "name": "No menu" }"#, FULL_MANIFEST] {
            let scan = scan_of("menu-absent", manifest);
            assert!(scan.logs.is_empty(), "for {manifest}: {:?}", scan.logs);
            assert_eq!(scan.plugins.len(), 1, "for {manifest}");
            assert!(scan.plugins[0].menu.is_empty(), "for {manifest}");
        }
    }

    #[test]
    fn menu_rows_keep_plugin_order_then_declaration_order() {
        // Directory order first (the scan's rule for every key), then
        // each plugin's declaration order, whatever the labels and the
        // commands sort by.
        let dir = TempDir::new("menu-order");
        for (id, menu) in [
            ("zzz", r#"[{ "label": "Search", "command": "upper" }]"#),
            (
                "aaa",
                r#"[{ "label": "Zed", "command": "upper" },
                    { "label": "Abc", "command": "lower" }]"#,
            ),
        ] {
            let plugin = dir.plugin(id);
            let manifest = format!(
                r#"{{ "commands": [
                    {{ "id": "upper", "description": "Up" }},
                    {{ "id": "lower", "description": "Down" }}
                ], "menu": {menu} }}"#
            );
            fs::write(plugin.join(MANIFEST_FILE_NAME), manifest).expect("write manifest");
        }
        let scan = scan(&dir.0);
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        assert_eq!(ids(&scan), ["aaa", "zzz"]);
        assert_eq!(
            menu_addresses(&scan),
            [("Zed", "upper"), ("Abc", "lower"), ("Search", "upper")]
        );
    }

    #[test]
    fn each_menu_when_word_is_its_condition_and_an_absent_one_is_always() {
        // `selection` is the example's pin above; `word`, an absent
        // `when`, and an explicit `null` read here.
        let scan = scan_of(
            "menu-when",
            r#"{ "commands": [
                { "id": "a", "description": "a" },
                { "id": "b", "description": "b" },
                { "id": "c", "description": "c" }
            ], "menu": [
                { "label": "W", "command": "a", "when": "word" },
                { "label": "A", "command": "b" },
                { "label": "N", "command": "c", "when": null }
            ] }"#,
        );
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        let conditions: Vec<MenuWhen> = scan.plugins[0]
            .menu
            .iter()
            .map(|row| row.condition)
            .collect();
        assert_eq!(
            conditions,
            [MenuWhen::Word, MenuWhen::Always, MenuWhen::Always]
        );
    }

    // --- declared tab-menu rows: the `tab-menu` key and its scan
    // (plugin-tab-menu, PTM-1) ---

    /// The spec's example manifest, verbatim: one plugin putting one
    /// declared command on a tab's own menu. The "Tab menu rows" page
    /// carries the same text, and
    /// `the_docs_carry_the_tab_menu_example_verbatim` holds the two
    /// equal.
    const TAB_MENU_EXAMPLE: &str = r#"{
  "name": "Tab helpers",
  "commands": [
    { "id": "pin-this", "description": "Pin or unpin the tab the menu opened on" }
  ],
  "tab-menu": [
    { "label": "Pin or unpin", "command": "pin-this" }
  ]
}"#;

    /// The scan's fault table, the rows that skip one entry for one
    /// fault of its own keys: each a whole `tab-menu` array over a
    /// manifest declaring `pin-this`, and the line it costs (after
    /// `p: `). The repeat row, the `when` row, and the unknown-key row
    /// ride the pins that own their rules.
    const TAB_MENU_ROW_FAULTS: [(&str, &str); 6] = [
        (
            r#"[{ "command": "pin-this" }]"#,
            "a tab-menu row is missing its 'label'; skipping the row",
        ),
        (
            r#"[{ "label": 5, "command": "pin-this" }]"#,
            "a tab-menu row has a 'label' that is not a string; skipping the row",
        ),
        (
            r#"[{ "label": "  ", "command": "pin-this" }]"#,
            "a tab-menu row has a blank 'label'; skipping the row",
        ),
        (
            r#"[{ "label": "Pin" }]"#,
            "tab-menu row 'Pin' is missing its 'command'; skipping the row",
        ),
        (
            r#"[{ "label": "Pin", "command": 7 }]"#,
            "tab-menu row 'Pin' has a 'command' that is not a string; skipping the row",
        ),
        (
            r#"[{ "label": "Pin", "command": "nope" }]"#,
            "tab-menu row 'Pin' names command 'nope' the manifest does not declare; \
             skipping the row",
        ),
    ];

    /// The refusal a `when` on the tab-menu row `label` costs (after
    /// `p: `).
    fn tab_menu_when_line(label: &str) -> String {
        format!("tab-menu row '{label}' has a 'when'; tab-menu rows always show; skipping the row")
    }

    /// A plugin dir `p` declaring the command `pin-this` and the
    /// `tab-menu` array `tab_menu`, scanned.
    fn tab_menu_scan(tag: &str, tab_menu: &str) -> PluginScan {
        let manifest = format!(
            r#"{{ "commands": [
                {{ "id": "pin-this", "description": "Pin" }}
            ], "tab-menu": {tab_menu} }}"#
        );
        scan_of(tag, &manifest)
    }

    /// The `(label, command)` of every tab-menu row a scan holds,
    /// plugin by plugin, in declaration order.
    fn tab_menu_addresses(scan: &PluginScan) -> Vec<(&str, &str)> {
        scan.plugins
            .iter()
            .flat_map(|plugin| plugin.tab_menu.iter())
            .map(|row| (row.label.as_str(), row.command.as_str()))
            .collect()
    }

    #[test]
    fn the_specs_example_parses_into_its_tab_menu_rows() {
        // The spec's example is what a plugin author copies: it scans
        // into its one row with no line, and the command still reads.
        let scan = scan_of("tab-menu-example", TAB_MENU_EXAMPLE);
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        let plugin = &scan.plugins[0];
        assert_eq!(plugin.display_name.as_deref(), Some("Tab helpers"));
        assert_eq!(
            plugin.commands,
            vec![DeclaredCommand {
                id: "pin-this".to_owned(),
                description: "Pin or unpin the tab the menu opened on".to_owned(),
            }]
        );
        assert_eq!(
            plugin.tab_menu,
            vec![DeclaredTabMenuRow {
                label: "Pin or unpin".to_owned(),
                command: "pin-this".to_owned(),
            }]
        );
    }

    #[test]
    fn a_tab_menu_row_fault_costs_exactly_one_line_and_its_row() {
        // One entry, one fault: each costs exactly its line, and the
        // plugin stands with no row.
        for (tab_menu, line) in TAB_MENU_ROW_FAULTS {
            let scan = tab_menu_scan("tab-menu-fault", tab_menu);
            assert_eq!(scan.logs, vec![format!("p: {line}")], "for {tab_menu}");
            assert_eq!(scan.plugins.len(), 1, "the plugin stands for {tab_menu}");
            assert!(scan.plugins[0].tab_menu.is_empty(), "for {tab_menu}");
        }
        // Several faults on one row cost the first line only, in the
        // table's order: a label's fault before a command's.
        for (tab_menu, line) in [
            (
                r#"[{ "command": 7 }]"#,
                "a tab-menu row is missing its 'label'; skipping the row",
            ),
            (
                r#"[{ "label": 5, "command": 7 }]"#,
                "a tab-menu row has a 'label' that is not a string; skipping the row",
            ),
            (
                r#"[{ "label": "  ", "command": "nope" }]"#,
                "a tab-menu row has a blank 'label'; skipping the row",
            ),
        ] {
            let scan = tab_menu_scan("tab-menu-faults-first", tab_menu);
            assert_eq!(scan.logs, vec![format!("p: {line}")], "for {tab_menu}");
            assert!(scan.plugins[0].tab_menu.is_empty(), "for {tab_menu}");
        }
        // A row refused for its own fault reserves nothing: the same
        // command on the row after it stands.
        let scan = tab_menu_scan(
            "tab-menu-fault-reserves-nothing",
            r#"[{ "label": "Bad", "command": "pin-this", "when": "selection" },
                { "label": "Good", "command": "pin-this" }]"#,
        );
        assert_eq!(scan.logs, vec![format!("p: {}", tab_menu_when_line("Bad"))]);
        assert_eq!(tab_menu_addresses(&scan), [("Good", "pin-this")]);
    }

    #[test]
    fn a_tab_menu_row_with_several_faults_costs_the_first_line_only() {
        // Two rows of one plugin may not share a command: the later row
        // costs its line and the first stands. A row that repeats a
        // command and carries a `when` costs the repeat line alone,
        // since the table lists the repeat before the `when` refusal.
        let repeat = "tab-menu row 'Again' repeats command 'pin-this'; skipping the row";
        for again in [
            r#"{ "label": "Again", "command": "pin-this" }"#,
            r#"{ "label": "Again", "command": "pin-this", "when": "selection" }"#,
        ] {
            let tab_menu = format!(r#"[{{ "label": "Pin", "command": "pin-this" }}, {again}]"#);
            let scan = tab_menu_scan("tab-menu-repeat", &tab_menu);
            assert_eq!(scan.logs, vec![format!("p: {repeat}")], "for {tab_menu}");
            assert_eq!(
                tab_menu_addresses(&scan),
                [("Pin", "pin-this")],
                "for {tab_menu}"
            );
        }
    }

    #[test]
    fn an_unknown_tab_menu_row_key_is_one_line_and_the_row_stands() {
        // The manifest's rule: an unknown key is logged and ignored.
        let scan = tab_menu_scan(
            "tab-menu-unknown-key",
            r#"[{ "label": "Pin", "command": "pin-this", "icon": "x" }]"#,
        );
        assert_eq!(
            scan.logs,
            vec!["p: ignoring unknown tab-menu-row key 'icon'".to_owned()]
        );
        assert_eq!(tab_menu_addresses(&scan), [("Pin", "pin-this")]);
    }

    #[test]
    fn a_when_on_a_tab_menu_row_is_refused_at_its_table_position() {
        // The host cannot honor a condition on a row that always
        // shows, so a `when` refuses the row: one line, the refusal's
        // own, whatever value the key carries. It is the row's refusal
        // and never an unknown key, so it draws no second line.
        for when in [r#""selection""#, "1", "null"] {
            let tab_menu = format!(
                r#"[{{ "label": "Pin", "command": "pin-this", "when": {when} }},
                    {{ "label": "Good", "command": "pin-this" }}]"#
            );
            let scan = tab_menu_scan("tab-menu-when", &tab_menu);
            assert_eq!(
                scan.logs,
                vec![format!("p: {}", tab_menu_when_line("Pin"))],
                "for a `when` of {when}"
            );
            assert_eq!(
                tab_menu_addresses(&scan),
                [("Good", "pin-this")],
                "for a `when` of {when}"
            );
        }
        // Another unknown key beside it still draws its own line,
        // ahead of the refusal.
        let scan = tab_menu_scan(
            "tab-menu-when-and-unknown",
            r#"[{ "label": "Pin", "command": "pin-this", "when": "selection", "icon": "x" }]"#,
        );
        assert_eq!(
            scan.logs,
            vec![
                "p: ignoring unknown tab-menu-row key 'icon'".to_owned(),
                format!("p: {}", tab_menu_when_line("Pin")),
            ]
        );
    }

    #[test]
    fn a_tab_menu_that_is_not_an_array_skips_the_plugin_with_one_line() {
        // A structural fault of the key is the manifest's, as every
        // key's is: the parse fails, the plugin is skipped, and the one
        // line is the parse's own.
        for bad in [
            r#"{ "tab-menu": [ "pin-this" ] }"#,
            r#"{ "tab-menu": {} }"#,
            r#"{ "tab-menu": "pin-this" }"#,
        ] {
            let scan = scan_of("tab-menu-not-array", bad);
            assert!(scan.plugins.is_empty(), "for {bad}: {:?}", scan.plugins);
            assert_eq!(scan.logs.len(), 1, "for {bad}: {:?}", scan.logs);
            assert!(
                scan.logs[0].starts_with("skipped p: plugin.json: "),
                "for {bad}: {:?}",
                scan.logs[0]
            );
        }
    }

    #[test]
    fn a_manifest_without_the_tab_menu_key_declares_none() {
        // A plugin written before this module scans as it did: no
        // line, no row, with or without the manifest's other keys.
        for manifest in [r#"{ "name": "No tab menu" }"#, FULL_MANIFEST] {
            let scan = scan_of("tab-menu-absent", manifest);
            assert!(scan.logs.is_empty(), "for {manifest}: {:?}", scan.logs);
            assert_eq!(scan.plugins.len(), 1, "for {manifest}");
            assert!(scan.plugins[0].tab_menu.is_empty(), "for {manifest}");
        }
    }

    #[test]
    fn tab_menu_rows_keep_plugin_order_then_declaration_order() {
        // Directory order first (the scan's rule for every key), then
        // each plugin's declaration order, whatever the labels and the
        // commands sort by.
        let dir = TempDir::new("tab-menu-order");
        for (id, tab_menu) in [
            ("zzz", r#"[{ "label": "Search", "command": "pin-this" }]"#),
            (
                "aaa",
                r#"[{ "label": "Zed", "command": "pin-this" },
                    { "label": "Abc", "command": "unpin-this" }]"#,
            ),
        ] {
            let plugin = dir.plugin(id);
            let manifest = format!(
                r#"{{ "commands": [
                    {{ "id": "pin-this", "description": "Pin" }},
                    {{ "id": "unpin-this", "description": "Unpin" }}
                ], "tab-menu": {tab_menu} }}"#
            );
            fs::write(plugin.join(MANIFEST_FILE_NAME), manifest).expect("write manifest");
        }
        let scan = scan(&dir.0);
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        assert_eq!(ids(&scan), ["aaa", "zzz"]);
        assert_eq!(
            tab_menu_addresses(&scan),
            [
                ("Zed", "pin-this"),
                ("Abc", "unpin-this"),
                ("Search", "pin-this")
            ]
        );
    }

    #[test]
    fn a_command_declared_after_its_tab_menu_row_resolves() {
        // A row is checked against the whole `commands` array,
        // wherever the key stands in the manifest: a command declared
        // below its row still resolves.
        let scan = scan_of(
            "tab-menu-command-after-row",
            r#"{ "tab-menu": [ { "label": "Pin", "command": "pin-this" } ],
                "commands": [ { "id": "pin-this", "description": "Pin" } ] }"#,
        );
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        assert_eq!(tab_menu_addresses(&scan), [("Pin", "pin-this")]);
    }

    #[test]
    fn one_command_stands_on_a_menu_row_and_a_tab_menu_row() {
        // The two keys are two menus: the repeat rule holds inside one
        // `tab-menu` array alone, and a command may run from a `menu`
        // row and a `tab-menu` row alike.
        let scan = scan_of(
            "tab-menu-and-menu",
            r#"{ "commands": [ { "id": "pin-this", "description": "Pin" } ],
                "menu": [ { "label": "Pin at the pointer", "command": "pin-this" } ],
                "tab-menu": [ { "label": "Pin or unpin", "command": "pin-this" } ] }"#,
        );
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        assert_eq!(menu_addresses(&scan), [("Pin at the pointer", "pin-this")]);
        assert_eq!(tab_menu_addresses(&scan), [("Pin or unpin", "pin-this")]);
    }

    // --- the embedded plugins (panel-bands, PB7) ---

    /// A plugin dir `id` holding only `manifest`, in a scratch root.
    fn plugin_dir(root: &TempDir, id: &str, manifest: &str) -> PathBuf {
        let plugin = root.plugin(id);
        fs::write(plugin.join(MANIFEST_FILE_NAME), manifest).expect("the manifest");
        plugin
    }

    /// The scan's plugin ids, in order.
    fn ids(scan: &PluginScan) -> Vec<&str> {
        scan.plugins
            .iter()
            .map(|plugin| plugin.id.as_str())
            .collect()
    }

    /// The embedded plugins hold the pinned order (clickable-text
    /// spec, link-hooks task 8): `core-chips`, `core-labels`, then
    /// `core-links` — the chain's last seat reads the list's own order.
    #[test]
    fn core_plugins_holds_the_three_in_pinned_order() {
        let ids: Vec<&str> = core_plugins().iter().map(|plugin| plugin.id).collect();
        assert_eq!(
            ids,
            [CORE_CHIPS_ID, CORE_LABELS_ID, CORE_LINKS_ID],
            "core-chips, core-labels, core-links last: {ids:?}"
        );
    }

    /// A user dir named `core-links` shadows the embedded one whole
    /// (clickable-text spec): the user's rules stand, one shadow line,
    /// and `core-chips` and `core-labels` are untouched beside them.
    #[test]
    fn a_user_dir_named_core_links_shadows_the_embedded_one() {
        let root = TempDir::new("embedded-shadow-links");
        plugin_dir(&root, "core-links", r#"{ "name": "The user's own rules" }"#);
        let mut scan = scan(&root.0);
        merge_embedded(&mut scan, core_plugins());
        assert_eq!(
            ids(&scan),
            ["core-chips", "core-labels", "core-links"],
            "chips and labels stand, links is the user's own"
        );
        let user = &scan.plugins[2];
        assert!(!user.embedded, "the user's dir, not the binary's");
        assert_eq!(user.display_name.as_deref(), Some("The user's own rules"));
        assert_eq!(
            scan.logs,
            vec![format!(
                "{CORE_LINKS_ID}: shadowed whole by the user's plugin dir with its id"
            )],
            "one line"
        );
    }

    #[test]
    fn the_core_plugins_are_the_chips_the_labels_and_the_links_floor() {
        assert_eq!(
            core_plugins().len(),
            3,
            "the binary ships the core chips, the core labels and the links floor: {:?}",
            core_plugins()
        );
        let links = core_plugins()
            .last()
            .expect("the links floor rides the list");
        assert_eq!(links.id, CORE_LINKS_ID, "the chain's last seat");
        let core = core_plugins()
            .iter()
            .find(|plugin| plugin.id == CORE_CHIPS_ID)
            .expect("the core chips ride the list");
        let (data, logs) = parse_manifest(core.id, core.manifest);
        assert!(logs.is_empty(), "{logs:?}");
        let data = data.expect("the embedded manifest parses");
        assert_eq!(data.activation, Activation::AtStartup);
        assert_eq!(
            data.bands,
            vec![DeclaredBand {
                id: CHIPS_BAND_ID.to_owned(),
                edge: DeclaredEdge::Free
            }],
            "the band the chord and the palette row name"
        );
        assert!(
            data.commands.is_empty()
                && data.settings.is_empty()
                && data.styles.is_empty()
                && data.profiles.is_empty(),
            "no command, no setting row, no rule, no profile"
        );
        assert!(!core.script.trim().is_empty(), "the script rides along");
        // The links floor (link-hooks task 8): startup, no bands, no
        // declared rows — the script carries the rules whole.
        let (links_data, links_logs) = parse_manifest(links.id, links.manifest);
        assert!(links_logs.is_empty(), "{links_logs:?}");
        let links_data = links_data.expect("the embedded manifest parses");
        assert_eq!(links_data.activation, Activation::AtStartup);
        assert!(
            links_data.bands.is_empty()
                && links_data.commands.is_empty()
                && links_data.settings.is_empty()
                && links_data.styles.is_empty()
                && links_data.profiles.is_empty()
                && links_data.panels.is_empty()
                && links_data.menu.is_empty()
                && links_data.tab_menu.is_empty(),
            "the floor declares nothing but its load"
        );
        assert!(
            links.script.contains("That file is on another machine"),
            "the warn text the chain pins rides in the script"
        );
        assert!(!links.script.trim().is_empty(), "the script rides along");
    }

    /// Every embedded script byte-compiles under the crate's vendored
    /// Lua (never executed here — the runtime pins exercise them):
    /// a syntax error in the binary's own text fails the gate.
    #[test]
    fn the_embedded_scripts_byte_compile_under_the_vendored_lua() {
        let lua = mlua::Lua::new();
        for plugin in core_plugins() {
            lua.load(plugin.script)
                .set_name(plugin.id)
                .into_function()
                .unwrap_or_else(|err| panic!("{} would not compile: {err}", plugin.id));
        }
    }

    #[test]
    fn the_core_labels_plugin_declares_its_door_and_a_rule_per_word() {
        use crate::core::slots::SlotColor;
        use crate::core::style_engine::{Declaration, StyleNode};

        let core = core_plugins()
            .iter()
            .find(|plugin| plugin.id == CORE_LABELS_ID)
            .expect("the core labels ride the list");
        let (data, logs) = parse_manifest(core.id, core.manifest);
        assert!(logs.is_empty(), "{logs:?}");
        let data = data.expect("the embedded manifest parses");
        assert_eq!(data.activation, Activation::AtStartup);
        assert_eq!(
            data.commands,
            vec![DeclaredCommand {
                id: "tab-label".to_owned(),
                description: "Label the tab, or clear its label".to_owned(),
            }],
            "the command the row runs and the palette lists"
        );
        assert_eq!(
            data.tab_menu,
            vec![DeclaredTabMenuRow {
                label: "Label…".to_owned(),
                command: "tab-label".to_owned(),
            }],
            "the one row on the tab's menu, under Plugins"
        );
        assert!(
            data.settings.is_empty() && data.profiles.is_empty(),
            "no settings row, no profile"
        );
        assert_eq!(
            data.styles.len(),
            crate::core::tabs::PALETTE_WORDS.len(),
            "one rule per palette word"
        );
        for word in crate::core::tabs::PALETTE_WORDS {
            let node = StyleNode {
                element: "tab-badge",
                classes: &[word],
                id: None,
                inline: &[],
            };
            let rule = data
                .styles
                .iter()
                .find(|rule| rule.selector.matches(&node))
                .unwrap_or_else(|| panic!("no `tab-badge.{word}` rule"));
            assert!(
                rule.declarations
                    .contains(&Declaration::Color(SlotColor::Token(word.to_owned()))),
                "`tab-badge.{word}` declares color {word}: {:?}",
                rule.declarations
            );
        }
        assert!(!core.script.trim().is_empty(), "the script rides along");
    }

    #[test]
    fn the_merge_makes_the_core_plugin_stand_over_a_missing_dir() {
        let root = TempDir::new("embedded-missing");
        let missing = root.0.join("nothing");
        let mut scan = scan(&missing);
        assert!(
            scan.plugins.is_empty(),
            "the scan of a missing dir is empty"
        );
        merge_embedded(&mut scan, core_plugins());
        assert_eq!(ids(&scan), ["core-chips", "core-labels", "core-links"]);
        let core = &scan.plugins[0];
        assert!(
            core.embedded && core.has_script && core.has_manifest,
            "marked embedded, with a script and a manifest"
        );
        assert_eq!(
            core.bands,
            vec![DeclaredBand {
                id: "chips".to_owned(),
                edge: DeclaredEdge::Free
            }]
        );
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    }

    #[test]
    fn the_merge_puts_the_core_plugin_before_the_dirs_plugins() {
        let root = TempDir::new("embedded-order");
        plugin_dir(&root, "aaa", r#"{ "name": "First by id" }"#);
        plugin_dir(&root, "zzz", r#"{ "name": "Last by id" }"#);
        let mut scan = scan(&root.0);
        assert_eq!(ids(&scan), ["aaa", "zzz"]);
        merge_embedded(&mut scan, core_plugins());
        assert_eq!(
            ids(&scan),
            ["core-chips", "core-labels", "core-links", "aaa", "zzz"],
            "first, in list order, whatever the plugin ids' order"
        );
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
    }

    #[test]
    fn a_user_dir_with_the_core_plugin_s_id_shadows_it_whole_at_one_line() {
        let root = TempDir::new("embedded-shadow");
        plugin_dir(&root, "core-chips", r#"{ "name": "The user's own" }"#);
        let mut scan = scan(&root.0);
        merge_embedded(&mut scan, core_plugins());
        assert_eq!(
            ids(&scan),
            ["core-labels", "core-links", "core-chips"],
            "the embedded labels and links first, then the user's chips in its place"
        );
        let user = &scan.plugins[2];
        assert!(!user.embedded, "the user's dir, not the binary's");
        assert_eq!(user.display_name.as_deref(), Some("The user's own"));
        assert_eq!(
            scan.logs,
            vec![format!(
                "{CORE_CHIPS_ID}: shadowed whole by the user's plugin dir with its id"
            )],
            "one line"
        );
    }

    #[test]
    fn a_user_dir_with_the_core_labels_s_id_shadows_it_whole_at_one_line() {
        let root = TempDir::new("embedded-shadow-labels");
        plugin_dir(&root, "core-labels", r#"{ "name": "The user's own" }"#);
        let mut scan = scan(&root.0);
        merge_embedded(&mut scan, core_plugins());
        assert_eq!(
            ids(&scan),
            ["core-chips", "core-links", "core-labels"],
            "the chips and the links first, then the user's labels in its place"
        );
        let user = &scan.plugins[2];
        assert!(!user.embedded, "the user's dir, not the binary's");
        assert_eq!(user.display_name.as_deref(), Some("The user's own"));
        assert_eq!(
            scan.logs,
            vec![format!(
                "{CORE_LABELS_ID}: shadowed whole by the user's plugin dir with its id"
            )],
            "one line"
        );
    }

    #[test]
    fn the_merge_carries_an_embedded_plugins_tab_menu_rows() {
        // An embedded plugin is built field by field, so its tab-menu
        // rows reach the merged scan as every declared key does.
        let embedded = [EmbeddedPlugin {
            id: "core-pins",
            manifest: r#"{ "commands": [ { "id": "pin-this", "description": "Pin" } ],
                "tab-menu": [ { "label": "Pin or unpin", "command": "pin-this" } ] }"#,
            script: "",
        }];
        let mut scan = PluginScan::default();
        merge_embedded(&mut scan, &embedded);
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        assert_eq!(
            tab_menu_addresses(&scan),
            [("Pin or unpin", "pin-this")],
            "the embedded plugin's row stands on the merged scan"
        );
    }

    // --- the menu rows' docs pins (context-menu-rows, CM5) ---

    /// The Menu rows subsection of docs/docs/plugin-manifest.md: from its heading
    /// to the next heading of any level.
    fn menu_rows_doc_section() -> String {
        let doc = plugins_doc();
        let rest = &doc[doc.find("### Menu rows").expect("the Menu rows subsection")..];
        rest.split_once("\n##")
            .map_or(rest, |(section, _)| section)
            .to_owned()
    }

    #[test]
    fn the_docs_carry_the_menu_example_verbatim() {
        // The spec's example is the docs' example, byte for byte: what
        // the scan pin parses is what a plugin author copies.
        assert!(
            plugins_doc().contains(MENU_EXAMPLE),
            "docs/docs/plugin-manifest.md's Menu rows example must carry the spec's JSON verbatim"
        );
    }

    #[test]
    fn every_key_in_the_docs_menu_table_is_one_the_scan_reads() {
        // The key table is an author's whole vocabulary: three keys, no
        // more, and each one the scan reads - set to a wrong type in an
        // otherwise sound row, it costs the row its structural line,
        // never the "unknown key" line an ignored key would draw.
        let keys: Vec<String> = doc_table(&menu_rows_doc_section(), "| Key |")
            .iter()
            .map(|row| backticked(&row[0]).to_owned())
            .collect();
        assert_eq!(keys.len(), 3, "the keys the scan reads: {keys:?}");
        for key in &keys {
            let manifest = format!(
                r#"{{ "commands": [ {{ "id": "upper", "description": "Up" }} ],
                    "menu": [ {{ "label": "L", "command": "upper", "{key}": [] }} ] }}"#
            );
            let scan = scan_of("docs-menu-key-read", &manifest);
            assert!(
                !scan
                    .logs
                    .iter()
                    .any(|line| line.contains("ignoring unknown menu-row key")),
                "the table lists '{key}' but the scan does not read it: {:?}",
                scan.logs
            );
        }
    }

    #[test]
    fn every_documented_menu_fault_costs_exactly_the_documented_line() {
        // The log-line table is executable: each row's first cell is a
        // real `menu` array over a manifest declaring `upper` and
        // `lower`, and scanning it costs exactly the line the middle
        // cell quotes, leaving the row as the last cell says.
        for row in doc_table(&menu_rows_doc_section(), "| A row like this |") {
            let rows: serde_json::Value = serde_json::from_str(backticked(&row[0]))
                .expect("the cell holds a JSON array of rows");
            let manifest = serde_json::json!({
                "commands": [
                    { "id": "upper", "description": "Up" },
                    { "id": "lower", "description": "Down" }
                ],
                "menu": rows,
            })
            .to_string();
            let scan = scan_of("docs-menu-fault-lines", &manifest);
            assert_eq!(
                scan.logs,
                vec![format!("p: {}", backticked(&row[1]))],
                "the documented line for {}",
                row[0]
            );
            let standing = usize::from(row[2] != "is skipped");
            assert_eq!(
                scan.plugins[0].menu.len(),
                standing,
                "the row {} for {}",
                row[2],
                row[0]
            );
        }
    }

    // --- the tab-menu rows' docs pins (plugin-tab-menu, PTM-1) ---

    /// The Tab menu rows subsection of docs/docs/plugin-manifest.md:
    /// from its heading to the next heading of any level.
    fn tab_menu_rows_doc_section() -> String {
        let doc = plugins_doc();
        let rest = &doc[doc
            .find("### Tab menu rows")
            .expect("the Tab menu rows subsection")..];
        rest.split_once("\n##")
            .map_or(rest, |(section, _)| section)
            .to_owned()
    }

    #[test]
    fn the_docs_carry_the_tab_menu_example_verbatim() {
        // The spec's example is the docs' example, byte for byte: what
        // the scan pin parses is what a plugin author copies.
        assert!(
            plugins_doc().contains(TAB_MENU_EXAMPLE),
            "docs/docs/plugin-manifest.md's Tab menu rows example must carry the spec's JSON verbatim"
        );
    }

    #[test]
    fn every_key_in_the_docs_tab_menu_table_is_one_the_scan_reads() {
        // The key table is an author's whole vocabulary: two keys, no
        // more, and each one the scan reads - set to a wrong type in an
        // otherwise sound row, it costs the row its structural line,
        // never the "unknown key" line an ignored key would draw.
        let keys: Vec<String> = doc_table(&tab_menu_rows_doc_section(), "| Key |")
            .iter()
            .map(|row| backticked(&row[0]).to_owned())
            .collect();
        assert_eq!(keys.len(), 2, "the keys the scan reads: {keys:?}");
        for key in &keys {
            let manifest = format!(
                r#"{{ "commands": [ {{ "id": "pin-this", "description": "Pin" }} ],
                    "tab-menu": [ {{ "label": "L", "command": "pin-this", "{key}": [] }} ] }}"#
            );
            let scan = scan_of("docs-tab-menu-key-read", &manifest);
            assert!(
                !scan
                    .logs
                    .iter()
                    .any(|line| line.contains("ignoring unknown tab-menu-row key")),
                "the table lists '{key}' but the scan does not read it: {:?}",
                scan.logs
            );
        }
    }

    #[test]
    fn every_documented_tab_menu_fault_costs_exactly_the_documented_line() {
        // The log-line table is executable: each row's first cell is a
        // real `tab-menu` array over a manifest declaring `pin-this`,
        // and scanning it costs exactly the line the middle cell
        // quotes, leaving the row as the last cell says.
        for row in doc_table(&tab_menu_rows_doc_section(), "| A row like this |") {
            let rows: serde_json::Value = serde_json::from_str(backticked(&row[0]))
                .expect("the cell holds a JSON array of rows");
            let manifest = serde_json::json!({
                "commands": [
                    { "id": "pin-this", "description": "Pin or unpin the tab the menu opened on" }
                ],
                "tab-menu": rows,
            })
            .to_string();
            let scan = scan_of("docs-tab-menu-fault-lines", &manifest);
            assert_eq!(
                scan.logs,
                vec![format!("p: {}", backticked(&row[1]))],
                "the documented line for {}",
                row[0]
            );
            let standing = usize::from(row[2] != "is skipped");
            assert_eq!(
                scan.plugins[0].tab_menu.len(),
                standing,
                "the row {} for {}",
                row[2],
                row[0]
            );
        }
    }

    #[test]
    fn every_documented_fault_costs_exactly_the_documented_line() {
        // The log-line table is executable: each row's first cell is a
        // real `profiles` array, and scanning it costs exactly the
        // line the middle cell quotes, leaving the row as the last
        // cell says.
        for row in doc_table(&profiles_doc_section(), "| A row like this |") {
            let rows: serde_json::Value = serde_json::from_str(backticked(&row[0]))
                .expect("the cell holds a JSON array of rows");
            let manifest = serde_json::json!({ "profiles": rows }).to_string();
            let scan = scan_of("docs-fault-lines", &manifest);
            assert_eq!(
                scan.logs,
                vec![format!("p: {}", backticked(&row[1]))],
                "the documented line for {}",
                row[0]
            );
            let standing = usize::from(row[2] != "is skipped");
            assert_eq!(
                scan.plugins[0].profiles.len(),
                standing,
                "the row {} for {}",
                row[2],
                row[0]
            );
        }
    }

    // --- declared permissions: the `permissions` key and its scan
    // (clipboard-signal, CS1) ---

    /// The spec's example manifest, verbatim (the Objective's; from
    /// CS5 on docs/docs/plugin-manifest.md's "Permissions" carries the same text):
    /// a plugin asking to be told of each clipboard change.
    const PERMISSIONS_EXAMPLE: &str = r#"{
  "name": "Clipboard echo",
  "permissions": ["clipboard-watch"],
  "activation": ["on_startup"]
}"#;

    /// The slugs of the permissions a one-plugin scan's plugin
    /// declares, in declaration order.
    fn permission_slugs(scan: &PluginScan) -> Vec<&'static str> {
        assert_eq!(scan.plugins.len(), 1, "{:?}", scan.plugins);
        scan.plugins[0]
            .permissions
            .iter()
            .map(Permission::slug)
            .collect()
    }

    #[test]
    fn a_permission_knows_its_slug_and_its_page_line() {
        // The vocabulary's one door: a slug it knows is its permission,
        // and any other word is none. Green beside its types from the
        // first run; a constant's pin has no other red.
        assert_eq!(Permission::ClipboardWatch.slug(), "clipboard-watch");
        assert_eq!(Permission::ClipboardWatch.line(), "Can watch the clipboard");
        assert_eq!(
            permission_of("clipboard-watch"),
            Some(Permission::ClipboardWatch)
        );
        assert_eq!(permission_of("read-terminal"), None);
    }

    #[test]
    fn the_specs_example_scans_into_its_permission() {
        // The spec's example is what a plugin author copies: it scans
        // into its one permission at no line, and its other keys read.
        let scan = scan_of("permissions-example", PERMISSIONS_EXAMPLE);
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        assert_eq!(permission_slugs(&scan), ["clipboard-watch"]);
        assert_eq!(scan.plugins[0].activation, Activation::AtStartup);
        assert_eq!(
            scan.plugins[0].display_name.as_deref(),
            Some("Clipboard echo")
        );
    }

    #[test]
    fn a_manifest_without_permissions_declares_none() {
        // A plugin written before the key is today's manifest, line for
        // line: no permission, and no new line. An empty array is the
        // same silence.
        let scan = scan_of("permissions-absent", FULL_MANIFEST);
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        assert!(scan.plugins[0].permissions.is_empty());
        let scan = scan_of("permissions-empty", r#"{ "permissions": [] }"#);
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        assert!(scan.plugins[0].permissions.is_empty());
    }

    /// The scan's fault table: each a whole `permissions` value, the
    /// one line it costs (after `p: `), and the slugs that stand.
    const PERMISSION_FAULTS: [(&str, &str, &[&str]); 4] = [
        (
            r#"["read-terminal"]"#,
            "ignoring unknown permission 'read-terminal'",
            &[],
        ),
        (r"[7]", "ignoring a permission that is not a string", &[]),
        (
            r#"["clipboard-watch", "clipboard-watch"]"#,
            "permission 'clipboard-watch' declared twice; keeping the first",
            &["clipboard-watch"],
        ),
        (
            r#"["clipboard-watch", "read-terminal"]"#,
            "ignoring unknown permission 'read-terminal'",
            &["clipboard-watch"],
        ),
    ];

    #[test]
    fn a_permission_fault_costs_exactly_one_line_and_its_cell() {
        for (value, line, standing) in PERMISSION_FAULTS {
            let manifest = format!(r#"{{ "permissions": {value} }}"#);
            let scan = scan_of("permission-faults", &manifest);
            assert_eq!(scan.logs, [format!("p: {line}")], "the line for {value}");
            assert_eq!(
                permission_slugs(&scan),
                standing,
                "the permissions that stand for {value}"
            );
        }
    }

    #[test]
    fn permissions_that_are_not_an_array_skip_the_plugin() {
        // A `permissions` that is not an array is a manifest of the
        // wrong shape: the parse's own line, and the plugin skipped.
        let scan = scan_of(
            "permissions-not-an-array",
            r#"{ "permissions": "clipboard-watch" }"#,
        );
        assert!(scan.plugins.is_empty());
        assert_eq!(scan.logs.len(), 1, "{:?}", scan.logs);
        assert!(
            scan.logs[0].starts_with("skipped p: plugin.json: "),
            "{:?}",
            scan.logs[0]
        );
    }

    #[test]
    fn clipboard_watchers_are_the_plugins_that_declare_the_permission() {
        // Three plugins in one dir, the outer two asking: the set is
        // those two ids, in dir order, and the plain one is out.
        let dir = TempDir::new("clipboard-watchers");
        for (id, manifest) in [
            ("aaa-watch", PERMISSIONS_EXAMPLE),
            ("bbb-plain", r#"{ "activation": ["on_startup"] }"#),
            ("ccc-watch", r#"{ "permissions": ["clipboard-watch"] }"#),
        ] {
            let plugin = dir.plugin(id);
            fs::write(plugin.join(MANIFEST_FILE_NAME), manifest).expect("write manifest");
        }
        let scan = scan(&dir.0);
        assert_eq!(scan.plugins.len(), 3, "{:?}", scan.logs);
        assert_eq!(
            clipboard_watchers(&scan.plugins),
            BTreeSet::from(["aaa-watch".to_owned(), "ccc-watch".to_owned()])
        );
    }

    // --- link-watch (clickable-text, link-hooks Task 1) ---

    #[test]
    fn link_watch_has_its_slug_and_its_plugins_page_line() {
        // The closed vocabulary's second arm: the slug a manifest
        // declares and the line the plugin's card shows. A constant's
        // pin has no other red.
        assert_eq!(Permission::LinkWatch.slug(), "link-watch");
        assert_eq!(
            Permission::LinkWatch.line(),
            "Can watch the links you point at"
        );
    }

    #[test]
    fn permission_of_answers_link_watch_for_its_slug() {
        // The vocabulary's one door answers the new slug, and a
        // manifest declaring it scans into it at no line.
        assert_eq!(permission_of("link-watch"), Some(Permission::LinkWatch));
        let scan = scan_of(
            "link-watch-declared",
            r#"{ "permissions": ["link-watch"] }"#,
        );
        assert!(scan.logs.is_empty(), "{:?}", scan.logs);
        assert_eq!(permission_slugs(&scan), ["link-watch"]);
    }

    #[test]
    fn an_unknown_permission_slug_still_answers_none() {
        // A slug outside the closed vocabulary costs what it cost
        // before the second arm: `None` from the door, one line from
        // the scan, and nothing granted.
        assert_eq!(permission_of("read-terminal"), None);
        assert_eq!(permission_of("watch-links"), None);
        let scan = scan_of("still-unknown", r#"{ "permissions": ["watch-links"] }"#);
        assert_eq!(
            scan.logs,
            ["p: ignoring unknown permission 'watch-links'"],
            "{:?}",
            scan.logs
        );
        assert!(scan.plugins[0].permissions.is_empty());
    }

    #[test]
    fn link_watchers_are_the_plugins_that_declare_the_permission_in_dir_order() {
        // Three plugins in one dir, the outer two asking — one for
        // both permissions — and the plain one out. The set is dir
        // order, and the clipboard set is untouched by the new arm.
        let dir = TempDir::new("link-watchers");
        for (id, manifest) in [
            ("aaa-watcher", r#"{ "permissions": ["link-watch"] }"#),
            ("bbb-plain", r#"{ "activation": ["on_startup"] }"#),
            (
                "ccc-watcher",
                r#"{ "permissions": ["clipboard-watch", "link-watch"] }"#,
            ),
        ] {
            let plugin = dir.plugin(id);
            fs::write(plugin.join(MANIFEST_FILE_NAME), manifest).expect("write manifest");
        }
        let scan = scan(&dir.0);
        assert_eq!(scan.plugins.len(), 3, "{:?}", scan.logs);
        assert_eq!(
            link_watchers(&scan.plugins),
            BTreeSet::from(["aaa-watcher".to_owned(), "ccc-watcher".to_owned()])
        );
        assert_eq!(
            clipboard_watchers(&scan.plugins),
            BTreeSet::from(["ccc-watcher".to_owned()])
        );
    }

    #[test]
    fn the_row_source_includes_a_permission_only_plugin() {
        // A plugin that declares only a permission still gets a card: a
        // group with no rows, no offers, and the permission. A plugin
        // with rows and no permission carries none.
        let mut watcher =
            plugin_with_row("clip", None, "k", SettingKind::Boolean { default: false });
        watcher.settings.clear();
        watcher.permissions = vec![Permission::ClipboardWatch];
        let loud = plugin_with_row("loud", None, "k", SettingKind::Boolean { default: false });
        let groups = settings_rows(&[watcher, loud], &StoreValues::new(), &[], None, &[]);
        let ids: Vec<&str> = groups.iter().map(|group| group.id.as_str()).collect();
        assert_eq!(ids, ["clip", "loud"], "both plugins get a group");
        assert!(groups[0].rows.is_empty());
        assert!(groups[0].profiles.is_empty());
        assert_eq!(groups[0].permissions, [Permission::ClipboardWatch]);
        assert!(
            groups[1].permissions.is_empty(),
            "rows and no permission carry none: {:?}",
            groups[1].permissions
        );
    }

    // --- the Permissions docs pins (clipboard-signal, CS5) ---

    /// The Permissions subsection of docs/docs/plugin-manifest.md: from its heading
    /// to the next heading of any level. The profiles doc pins slice
    /// the page from `### Profiles` on, so this section keeps to its
    /// own table headers.
    fn permissions_doc_section() -> String {
        let doc = plugins_doc();
        let rest = &doc[doc
            .find("### Permissions")
            .expect("the Permissions subsection")..];
        rest.split_once("\n##")
            .map_or(rest, |(section, _)| section)
            .to_owned()
    }

    #[test]
    fn the_docs_carry_the_permissions_example_verbatim() {
        // The spec's example is the docs' example, byte for byte: what
        // the scan pin parses is what a plugin author copies.
        assert!(
            plugins_doc().contains(PERMISSIONS_EXAMPLE),
            "docs/docs/plugin-manifest.md's Permissions example must carry the spec's JSON verbatim"
        );
    }

    #[test]
    fn every_permission_in_the_docs_table_is_one_the_scan_grants() {
        // The permission table is an author's whole vocabulary: every
        // slug it lists is one the scan grants, and the one the scan
        // knows is in it.
        let slugs: Vec<String> = doc_table(&permissions_doc_section(), "| Permission |")
            .iter()
            .map(|row| backticked(&row[0]).to_owned())
            .collect();
        assert!(!slugs.is_empty(), "the table lists the vocabulary");
        for slug in &slugs {
            assert!(
                permission_of(slug).is_some(),
                "the table lists '{slug}' but the scan grants no such permission"
            );
        }
        assert!(
            slugs
                .iter()
                .any(|slug| slug == Permission::ClipboardWatch.slug()),
            "the permission the scan knows is listed: {slugs:?}"
        );
    }

    #[test]
    fn every_documented_permission_fault_costs_exactly_the_documented_line() {
        // The log-line table is executable: each row's first cell is a
        // real `permissions` array, and scanning it costs exactly the
        // line the middle cell quotes, granting what the last cell says.
        for row in doc_table(&permissions_doc_section(), "| A `permissions` like this |") {
            let entries: serde_json::Value =
                serde_json::from_str(backticked(&row[0])).expect("the cell holds a JSON array");
            let manifest = serde_json::json!({ "permissions": entries }).to_string();
            let scan = scan_of("docs-permission-fault-lines", &manifest);
            assert_eq!(
                scan.logs,
                vec![format!("p: {}", backticked(&row[1]))],
                "the documented line for {}",
                row[0]
            );
            let granted = usize::from(row[2] != "is not granted");
            assert_eq!(
                permission_slugs(&scan).len(),
                granted,
                "the permission {} for {}",
                row[2],
                row[0]
            );
        }
    }

    // --- the Panels' docs pins (panel-float, PF9) ---

    /// The docs' example manifest, verbatim: a plugin declaring one
    /// Panel it floats on summon.
    const PANELS_EXAMPLE: &str = r#"{
  "name": "Review kit",
  "panels": [
    { "id": "review", "title": "Review", "on_summon": "float" }
  ]
}"#;

    /// The `### Panels` subsection of docs/docs/plugin-manifest.md: the
    /// manifest's, which stands before the section of the same name
    /// that carries the behaviour.
    fn panels_doc_section() -> String {
        let doc = plugins_doc();
        let rest = &doc[doc.find("### Panels\n").expect("the Panels subsection")..];
        rest.split_once("\n##")
            .map_or(rest, |(section, _)| section)
            .to_owned()
    }

    #[test]
    fn the_docs_carry_the_panels_example_verbatim() {
        assert!(
            plugins_doc().contains(PANELS_EXAMPLE),
            "docs/docs/plugin-manifest.md's Panels example must carry the spec's JSON verbatim"
        );
    }

    #[test]
    fn the_docs_panels_example_parses_exactly() {
        let scan = scan_of("docs-panels-example", PANELS_EXAMPLE);
        assert!(scan.logs.is_empty(), "at no line: {:?}", scan.logs);
        assert_eq!(
            scan.plugins[0].panels,
            vec![DeclaredPanel {
                id: "review".to_owned(),
                title: "Review".to_owned(),
                on_summon: SummonAct::Float,
            }],
            "one Panel, titled, floating on summon"
        );
    }

    #[test]
    fn every_key_in_the_docs_panels_table_is_one_the_scan_reads() {
        // The key table is an author's whole vocabulary: three keys,
        // no more, and each one the scan reads - set to a wrong type
        // in an otherwise sound row, it costs the row its structural
        // line, never the "unknown key" line an ignored key draws.
        let keys: Vec<String> = doc_table(&panels_doc_section(), "| Key |")
            .iter()
            .map(|row| backticked(&row[0]).to_owned())
            .collect();
        assert_eq!(keys.len(), 3, "the keys the scan reads: {keys:?}");
        for key in &keys {
            let manifest = format!(
                r#"{{ "panels": [ {{ "id": "review", "title": "Review", "{key}": [] }} ] }}"#
            );
            let scan = scan_of("docs-panels-key-read", &manifest);
            assert!(
                !scan
                    .logs
                    .iter()
                    .any(|line| line.contains("ignoring unknown panel key")),
                "the table lists '{key}' but the scan does not read it: {:?}",
                scan.logs
            );
        }
    }

    #[test]
    fn every_documented_panel_fault_costs_exactly_the_documented_line() {
        // The log-line table is executable: each row's first cell is a
        // real `panels` value, and scanning it costs exactly the line
        // the middle cell quotes, leaving the rows the last cell says.
        for row in doc_table(&panels_doc_section(), "| A `panels` like this |") {
            let panels: serde_json::Value = serde_json::from_str(backticked(&row[0]))
                .expect("the cell holds a JSON value for `panels`");
            let manifest = serde_json::json!({ "panels": panels }).to_string();
            let scan = scan_of("docs-panels-fault-lines", &manifest);
            assert_eq!(
                scan.logs,
                vec![format!("p: {}", backticked(&row[1]))],
                "the documented line for {}",
                row[0]
            );
            let standing = usize::from(row[2] != "is skipped");
            assert_eq!(
                scan.plugins[0].panels.len(),
                standing,
                "the rows {} for {}",
                row[2],
                row[0]
            );
        }
    }
}

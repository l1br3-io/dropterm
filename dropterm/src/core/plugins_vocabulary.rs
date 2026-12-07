// SPDX-License-Identifier: GPL-3.0-only

//! The plugin contract's vocabulary — every closed name the manifest,
//! the runtime port, and the docs pin to, in one table (SPEC.md
//! decision 9): manifest keys, command keys, setting-row keys and
//! kinds, profile keys, band keys and edge words, panel keys and
//! summon words, menu-row keys and when words, tab-menu-row keys, the
//! permission slug,
//! the activation tokens, the style-rule keys, the seven terminal
//! event names and the two other bus events, the twenty runtime
//! module names and their nested calls, the container words, and the
//! id grammar. Every artifact of the plugin-authoring initiative pins
//! to this table — the JSON schema, the validator verbs, the
//! `LuaCATS` stub, the examples — so a name drifts nowhere without
//! failing a test.
//!
//! Decision 9's lint contract, stated on the table as the chunk
//! requires: a name whose source cannot be mechanically pinned is
//! **advisory** — the lint warns, never errors — and `on(<event>)`
//! never errors, because custom event names are legal. The advisory
//! rows, by name: `right-rail`, `left-rail`, `chips` — runtime
//! container words whose legal set is open (any standing band id
//! joins the two rail words as a `panel_view` container), so no
//! mechanical pin closes the set and a lint may only warn.
//!
//! The walk behind the pins (2026-12-02, against the chunk inventory
//! verified at HEAD `39e35cff`): `status_segment` is mechanically
//! pinned — a `module.set` line in `lua_host.rs` — and carries its
//! retirement on the row: a status chip in the `chips` band replaced
//! it (panel-bands, 2026-11-29), so no downstream artifact may
//! document it as live. Every nested-call leaf is set on a named
//! `table.set`/`handle.set` line in `lua_host.rs` — none lives only
//! in a closure body — so the chunk's third advisory candidate yields
//! no advisory rows.

/// The group a closed name belongs to — one variant per inventory
/// group in the module's chunk, so a consumer (the schema, the
/// validator, the stub) can pin exactly the slice of the table it
/// speaks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VocabGroup {
    /// The `plugin.json` top-level keys.
    ManifestKey,
    /// The keys of one `commands[]` entry.
    CommandKey,
    /// The keys of one `settings[]` entry.
    SettingRowKey,
    /// The words a settings row's `type` may name.
    SettingKind,
    /// The keys of one `profiles[]` entry.
    ProfileKey,
    /// The keys of one `bands[]` entry.
    BandKey,
    /// The words a band's `edge` may name.
    EdgeWord,
    /// The keys of one `panels[]` entry.
    PanelKey,
    /// The words a panel's `on_summon` may name.
    SummonWord,
    /// The keys of one `menu[]` entry.
    MenuRowKey,
    /// The words a menu row's `when` may name; absence means always.
    WhenWord,
    /// The keys of one `tab-menu[]` entry.
    TabMenuRowKey,
    /// The slugs `permissions[]` may name.
    PermissionSlug,
    /// The tokens `activation[]` may name, plus the derived prefix.
    ActivationToken,
    /// The keys of one `styles[]` rule object.
    StyleRuleKey,
    /// The terminal's own bus events (docs/docs/plugins.md, Terminal
    /// events).
    TerminalEvent,
    /// The bus events outside the terminal's seven.
    BusEvent,
    /// The names the runtime port installs on the `dropterm` module.
    ModuleName,
    /// The calls on the tables and handles those module names carry.
    NestedCall,
    /// The words a panel view's `container` may name.
    ContainerWord,
    /// The id grammar and its reserved words.
    IdGrammar,
}

/// How a row's name is grounded. Decision 9: a pinned name is
/// mechanically enforced by a drift pin; an advisory name may only be
/// linted with a warning, never an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VocabPin {
    /// The named source site carries the name; a drift pin fails the
    /// build when the site and the table disagree.
    Pinned {
        /// The source the name is read from (a const path, a
        /// `module.set` line, a serde field, a match arm, a
        /// forwarding site).
        source: &'static str,
    },
    /// No mechanical pin closes the name — `reason` says why not.
    /// The lint warns, never errors.
    Advisory {
        /// Why the name cannot be mechanically pinned.
        reason: &'static str,
    },
}

/// One closed name in the plugin contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VocabRow {
    /// The name as the manifest, the script, or the docs spell it.
    pub name: &'static str,
    /// The group it belongs to.
    pub group: VocabGroup,
    /// Its ground: a mechanical source, or the advisory why.
    pub pin: VocabPin,
    /// For a derived, non-literal name: the grammar it is legal by.
    pub grammar: Option<&'static str>,
    /// Cross-references to same-named rows in other groups, and
    /// lifecycle facts (retired, reserved, payload rules).
    pub note: Option<&'static str>,
}

/// The vocabulary. Static: the names are the contract, not state.
static ROWS: &[VocabRow] = &[
    // ── Manifest keys (RawManifest's serde fields) ──
    VocabRow {
        name: "name",
        group: VocabGroup::ManifestKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawManifest",
        },
        grammar: None,
        note: Some("display only — the dir name stays the plugin's id; also a profile key"),
    },
    VocabRow {
        name: "commands",
        group: VocabGroup::ManifestKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawManifest",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "settings",
        group: VocabGroup::ManifestKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawManifest",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "profiles",
        group: VocabGroup::ManifestKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawManifest",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "bands",
        group: VocabGroup::ManifestKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawManifest",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "panels",
        group: VocabGroup::ManifestKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawManifest",
        },
        grammar: None,
        note: Some("name repeats as a module name (the panels calls)"),
    },
    VocabRow {
        name: "menu",
        group: VocabGroup::ManifestKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawManifest",
        },
        grammar: None,
        note: Some("the terminal's context menu; a tab's own menu is the tab-menu key"),
    },
    VocabRow {
        name: "tab-menu",
        group: VocabGroup::ManifestKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawManifest",
        },
        grammar: None,
        note: Some("a tab's own right-click menu; the terminal's context menu is the menu key"),
    },
    VocabRow {
        name: "permissions",
        group: VocabGroup::ManifestKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawManifest",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "styles",
        group: VocabGroup::ManifestKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawManifest",
        },
        grammar: None,
        note: Some("name repeats as a module name (dropterm.styles)"),
    },
    VocabRow {
        name: "activation",
        group: VocabGroup::ManifestKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawManifest",
        },
        grammar: None,
        note: Some("the tokens it names are the activation-token rows"),
    },
    // ── Command keys (RawCommand's serde fields) ──
    VocabRow {
        name: "id",
        group: VocabGroup::CommandKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawCommand",
        },
        grammar: Some("lowercase slug — see the id-grammar row"),
        note: Some("the slug rule and its cross-group repeats live in the id-grammar group"),
    },
    VocabRow {
        name: "description",
        group: VocabGroup::CommandKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawCommand",
        },
        grammar: None,
        note: Some("name repeats as a setting-row key"),
    },
    // ── Setting-row keys (RawSetting's serde fields) ──
    VocabRow {
        name: "key",
        group: VocabGroup::SettingRowKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawSetting",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "type",
        group: VocabGroup::SettingRowKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawSetting (rename = \"type\")",
        },
        grammar: None,
        note: Some("its legal words are the setting-kind rows"),
    },
    VocabRow {
        name: "label",
        group: VocabGroup::SettingRowKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawSetting",
        },
        grammar: None,
        note: Some("name repeats as a menu-row key and a tab-menu-row key"),
    },
    VocabRow {
        name: "default",
        group: VocabGroup::SettingRowKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawSetting",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "enum",
        group: VocabGroup::SettingRowKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawSetting (rename = \"enum\")",
        },
        grammar: None,
        note: Some(
            "the row's value list, required when type is enum; name repeats as a setting kind",
        ),
    },
    VocabRow {
        name: "description",
        group: VocabGroup::SettingRowKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawSetting",
        },
        grammar: None,
        note: Some("name repeats as a command key"),
    },
    // ── Setting kinds (build_setting_kind's arms) ──
    VocabRow {
        name: "boolean",
        group: VocabGroup::SettingKind,
        pin: VocabPin::Pinned {
            source: "arm of plugins_manifest::build_setting_kind",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "string",
        group: VocabGroup::SettingKind,
        pin: VocabPin::Pinned {
            source: "arm of plugins_manifest::build_setting_kind",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "number",
        group: VocabGroup::SettingKind,
        pin: VocabPin::Pinned {
            source: "arm of plugins_manifest::build_setting_kind",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "enum",
        group: VocabGroup::SettingKind,
        pin: VocabPin::Pinned {
            source: "arm of plugins_manifest::build_setting_kind",
        },
        grammar: None,
        note: Some("name repeats as a setting-row key (the value list)"),
    },
    VocabRow {
        name: "array",
        group: VocabGroup::SettingKind,
        pin: VocabPin::Pinned {
            source: "arm of plugins_manifest::build_setting_kind",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "object",
        group: VocabGroup::SettingKind,
        pin: VocabPin::Pinned {
            source: "arm of plugins_manifest::build_setting_kind",
        },
        grammar: None,
        note: None,
    },
    // ── Profile keys (RawProfile's serde fields) ──
    VocabRow {
        name: "id",
        group: VocabGroup::ProfileKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawProfile",
        },
        grammar: Some("lowercase slug — see the id-grammar row"),
        note: None,
    },
    VocabRow {
        name: "name",
        group: VocabGroup::ProfileKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawProfile",
        },
        grammar: None,
        note: Some("name repeats as a manifest key (display only there)"),
    },
    VocabRow {
        name: "command",
        group: VocabGroup::ProfileKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawProfile",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "cwd",
        group: VocabGroup::ProfileKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawProfile",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "env",
        group: VocabGroup::ProfileKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawProfile",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "color-scheme",
        group: VocabGroup::ProfileKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawProfile (kebab-case color_scheme)",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "font-size",
        group: VocabGroup::ProfileKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawProfile (kebab-case font_size)",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "scrollback-lines",
        group: VocabGroup::ProfileKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawProfile (kebab-case scrollback_lines)",
        },
        grammar: None,
        note: None,
    },
    // ── Band keys (RawBand's serde fields) ──
    VocabRow {
        name: "id",
        group: VocabGroup::BandKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawBand",
        },
        grammar: Some("lowercase slug — see the id-grammar row"),
        note: None,
    },
    VocabRow {
        name: "edge",
        group: VocabGroup::BandKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawBand",
        },
        grammar: None,
        note: Some("its legal words are the edge-word rows"),
    },
    // ── Edge words (build_band's edge arms) ──
    VocabRow {
        name: "top",
        group: VocabGroup::EdgeWord,
        pin: VocabPin::Pinned {
            source: "edge arm of plugins_manifest::build_band",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "bottom",
        group: VocabGroup::EdgeWord,
        pin: VocabPin::Pinned {
            source: "edge arm of plugins_manifest::build_band",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "free",
        group: VocabGroup::EdgeWord,
        pin: VocabPin::Pinned {
            source: "edge arm of plugins_manifest::build_band",
        },
        grammar: None,
        note: Some("resolved against the drawer's anchor by the band set, not the scan"),
    },
    // ── Panel keys (RawPanel's serde fields) ──
    VocabRow {
        name: "id",
        group: VocabGroup::PanelKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawPanel",
        },
        grammar: Some("lowercase slug — see the id-grammar row"),
        note: None,
    },
    VocabRow {
        name: "title",
        group: VocabGroup::PanelKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawPanel",
        },
        grammar: None,
        note: Some("name repeats as a terminal event (the OSC 0/2 report)"),
    },
    VocabRow {
        name: "on_summon",
        group: VocabGroup::PanelKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawPanel (spelled snake-case as the key)",
        },
        grammar: None,
        note: Some("its legal words are the summon-word rows"),
    },
    // ── Summon words (build_panel's on_summon arms) ──
    VocabRow {
        name: "reveal",
        group: VocabGroup::SummonWord,
        pin: VocabPin::Pinned {
            source: "on_summon arm of plugins_manifest::build_panel",
        },
        grammar: None,
        note: Some("the default when on_summon is absent"),
    },
    VocabRow {
        name: "float",
        group: VocabGroup::SummonWord,
        pin: VocabPin::Pinned {
            source: "on_summon arm of plugins_manifest::build_panel",
        },
        grammar: None,
        note: Some("name repeats as a nested call (panels.float)"),
    },
    // ── Menu-row keys (RawMenuRow's serde fields) ──
    VocabRow {
        name: "label",
        group: VocabGroup::MenuRowKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawMenuRow",
        },
        grammar: None,
        note: Some("name repeats as a setting-row key and a tab-menu-row key"),
    },
    VocabRow {
        name: "command",
        group: VocabGroup::MenuRowKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawMenuRow",
        },
        grammar: None,
        note: Some(
            "must name a command this manifest declares; name repeats as a tab-menu-row key and a module name",
        ),
    },
    VocabRow {
        name: "when",
        group: VocabGroup::MenuRowKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawMenuRow (rename = \"when\")",
        },
        grammar: None,
        note: Some("absence means always; its legal words are the when-word rows"),
    },
    // ── When words (build_menu_row's when arms) ──
    VocabRow {
        name: "selection",
        group: VocabGroup::WhenWord,
        pin: VocabPin::Pinned {
            source: "when arm of plugins_manifest::build_menu_row",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "word",
        group: VocabGroup::WhenWord,
        pin: VocabPin::Pinned {
            source: "when arm of plugins_manifest::build_menu_row",
        },
        grammar: None,
        note: None,
    },
    // ── Tab-menu-row keys (RawTabMenuRow's serde fields) ──
    VocabRow {
        name: "label",
        group: VocabGroup::TabMenuRowKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawTabMenuRow",
        },
        grammar: None,
        note: Some("name repeats as a menu-row key and a setting-row key"),
    },
    VocabRow {
        name: "command",
        group: VocabGroup::TabMenuRowKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawTabMenuRow",
        },
        grammar: None,
        note: Some(
            "must name a command this manifest declares; name repeats as a menu-row key and a module name",
        ),
    },
    // ── Permission slugs (permission_of's arms) ──
    VocabRow {
        name: "clipboard-watch",
        group: VocabGroup::PermissionSlug,
        pin: VocabPin::Pinned {
            source: "arm of plugins_manifest::permission_of",
        },
        grammar: None,
        note: Some("grants the clipboard-change event alone"),
    },
    VocabRow {
        name: "link-watch",
        group: VocabGroup::PermissionSlug,
        pin: VocabPin::Pinned {
            source: "arm of plugins_manifest::permission_of",
        },
        grammar: None,
        note: Some("grants the link-hover event alone"),
    },
    // ── Activation tokens (parse_manifest's activation arms) ──
    VocabRow {
        name: "on_startup",
        group: VocabGroup::ActivationToken,
        pin: VocabPin::Pinned {
            source: "activation arm of plugins_manifest::parse_manifest",
        },
        grammar: None,
        note: Some("the stronger token when both explicit ones are declared"),
    },
    VocabRow {
        name: "on_startup_finished",
        group: VocabGroup::ActivationToken,
        pin: VocabPin::Pinned {
            source: "activation arm of plugins_manifest::parse_manifest",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "on_command:<id>",
        group: VocabGroup::ActivationToken,
        pin: VocabPin::Pinned {
            source: "plugins_manifest::DeclaredCommand::activation_event",
        },
        grammar: Some(
            "derived prefix: `on_command:` + a declared command's id — never a literal token a manifest writes",
        ),
        note: Some("a lazy plugin loads on its first declared-command dispatch"),
    },
    // ── Style-rule keys (RawStyleRule's serde fields) ──
    VocabRow {
        name: "selector",
        group: VocabGroup::StyleRuleKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawStyleRule",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "declarations",
        group: VocabGroup::StyleRuleKey,
        pin: VocabPin::Pinned {
            source: "serde field on plugins_manifest::RawStyleRule",
        },
        grammar: None,
        note: None,
    },
    // ── Terminal events (the forwarding sites) ──
    VocabRow {
        name: "bell",
        group: VocabGroup::TerminalEvent,
        pin: VocabPin::Pinned {
            source: "forward_to_lua site in dropterm/src/terminal/view.rs (TermEvent::Bell)",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "title",
        group: VocabGroup::TerminalEvent,
        pin: VocabPin::Pinned {
            source: "forward_to_lua site in dropterm/src/terminal/view.rs (OSC 0/2 report)",
        },
        grammar: None,
        note: Some("change-gated: only when the title moves; name repeats as a panel key"),
    },
    VocabRow {
        name: "title-reset",
        group: VocabGroup::TerminalEvent,
        pin: VocabPin::Pinned {
            source: "forward_to_lua site in dropterm/src/terminal/view.rs (TermEvent::ResetTitle)",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "user-var-changed",
        group: VocabGroup::TerminalEvent,
        pin: VocabPin::Pinned {
            source: "forward_to_lua site in dropterm/src/terminal/view.rs (the OSC 1337 SetUserVar report)",
        },
        grammar: None,
        note: Some(
            "program-declared text, open like title; a scripted emit of the name stays a bus emit",
        ),
    },
    VocabRow {
        name: "command-started",
        group: VocabGroup::TerminalEvent,
        pin: VocabPin::Pinned {
            source: "forward_to_lua site in dropterm/src/terminal/view.rs (TermEvent::CommandStart, the OSC 133;C report)",
        },
        grammar: None,
        note: Some("a scripted emit of the name stays a bus emit"),
    },
    VocabRow {
        name: "child-exit",
        group: VocabGroup::TerminalEvent,
        pin: VocabPin::Pinned {
            source: "forward_to_lua site in dropterm/src/terminal/view.rs (OSC 133;D report)",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "exit",
        group: VocabGroup::TerminalEvent,
        pin: VocabPin::Pinned {
            source: "forward_to_lua site in dropterm/src/terminal/view.rs (the pane's teardown)",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "cwd-changed",
        group: VocabGroup::TerminalEvent,
        pin: VocabPin::Pinned {
            source: "the tick's title sync in dropterm/src/app_shell/tabs.rs (Shell::sync_tab_titles)",
        },
        grammar: None,
        note: Some(
            "change-gated: only when the latched working directory moves to a different known one; \
             a scripted emit of the name stays a bus emit",
        ),
    },
    VocabRow {
        name: "focus-gained",
        group: VocabGroup::TerminalEvent,
        pin: VocabPin::Pinned {
            source: "focus forward in dropterm/src/app_shell.rs",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "focus-lost",
        group: VocabGroup::TerminalEvent,
        pin: VocabPin::Pinned {
            source: "focus forward in dropterm/src/app_shell.rs",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "link-open",
        group: VocabGroup::TerminalEvent,
        pin: VocabPin::Pinned {
            source: "arm of lua_host::HostCommand::LinkOpen",
        },
        grammar: None,
        note: Some(
            "the chain: the first handled or warn wins, core-links answers last; a scripted emit of the name stays a bus emit",
        ),
    },
    VocabRow {
        name: "link-hover",
        group: VocabGroup::TerminalEvent,
        pin: VocabPin::Pinned {
            source: "hover forward in dropterm/src/app_shell.rs (Shell::apply_pane_signal's LinkHover arm)",
        },
        grammar: None,
        note: Some(
            "watch-only, sent only while a scanned plugin declares link-watch: reaches the declarers inside the hovered tab's scope, the leave fires with the tab alone, and a scripted emit of the name stays a bus emit",
        ),
    },
    // ── Other bus events ──
    VocabRow {
        name: "clipboard-change",
        group: VocabGroup::BusEvent,
        pin: VocabPin::Pinned {
            source: "lua_host::CLIPBOARD_CHANGE_EVENT",
        },
        grammar: None,
        note: Some("delivered only to the plugins holding the clipboard-watch permission"),
    },
    VocabRow {
        name: "status-refresh",
        group: VocabGroup::BusEvent,
        pin: VocabPin::Pinned {
            source: "lua_host::STATUS_REFRESH_EVENT",
        },
        grammar: None,
        note: Some(
            "reserved emit word: the host translates it into a requery, it never dispatches",
        ),
    },
    VocabRow {
        name: "slot-event",
        group: VocabGroup::BusEvent,
        pin: VocabPin::Pinned {
            source: "slots::SLOT_EVENT",
        },
        grammar: None,
        note: Some(
            "every interactive answer rides it: surface, slot, element_id and kind, \
             plus request_id and value where the kind carries them",
        ),
    },
    // ── Module names (the module.set lines; the runtime pin enforces) ──
    VocabRow {
        name: "on",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: Some("the lint over on(<event>) never errors — custom event names are legal"),
    },
    VocabRow {
        name: "emit",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "styles",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: Some("name repeats as a manifest key"),
    },
    VocabRow {
        name: "status_segment",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: Some(
            "retired 2026-11-29 (panel-bands): a status chip in the chips band replaces it; still registered for compatibility — never document it as live",
        ),
    },
    VocabRow {
        name: "tab_title",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "tab_chips",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "tab_rows",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "command",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: Some("name repeats as a menu-row key and a tab-menu-row key"),
    },
    VocabRow {
        name: "send_text",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "open_url",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: Some(
            "a link handler's call: one outbound open request; its opts table carries a boolean hide alone",
        ),
    },
    VocabRow {
        name: "hide",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: Some("a link handler's call: one outbound hide request"),
    },
    VocabRow {
        name: "run",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: Some(
            "a link handler's call: runs the palette row of that id on the ctx tab; no ctx tab drops with one line",
        ),
    },
    VocabRow {
        name: "dialog",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "panel_view",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: Some("its container option's words are the container-word rows"),
    },
    VocabRow {
        name: "output",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: Some("returns a channel handle whose methods are the output.* nested calls"),
    },
    VocabRow {
        name: "state",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "progress",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "tabs",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "clipboard",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "panels",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: Some("name repeats as a manifest key"),
    },
    VocabRow {
        name: "spawn",
        group: VocabGroup::ModuleName,
        pin: VocabPin::Pinned {
            source: "module.set line in lua_host.rs",
        },
        grammar: None,
        note: Some(
            "a handler's call: starts a command off the host thread and answers its id; the result comes back as a bus event under the name its opts table gives",
        ),
    },
    // ── Nested calls (the runtime pin enforces the whole set) ──
    VocabRow {
        name: "state.get",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "state_table.set in lua_host.rs",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "state.set",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "state_table.set in lua_host.rs",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "progress.open",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "progress.set in lua_host.rs",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "progress.advance",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "progress.set in lua_host.rs",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "progress.finish",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "progress.set in lua_host.rs",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "tabs.new",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "table.set in lua_host.rs (install_tabs)",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "tabs.select",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "table.set in lua_host.rs (install_tabs)",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "tabs.close",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "table.set in lua_host.rs (install_tabs)",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "tabs.rename",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "table.set in lua_host.rs (install_tabs)",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "tabs.duplicate",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "table.set in lua_host.rs (install_tabs)",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "tabs.move",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "table.set in lua_host.rs (install_tabs)",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "tabs.pin",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "table.set in lua_host.rs (install_tabs)",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "tabs.label",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "table.set in lua_host.rs (install_tabs)",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "tabs.list",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "table.set in lua_host.rs (install_tabs)",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "panels.open",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "table.set in lua_host.rs (install_panels)",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "panels.float",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "table.set in lua_host.rs (install_panels)",
        },
        grammar: None,
        note: Some("name repeats as a summon word"),
    },
    VocabRow {
        name: "panels.dock",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "table.set in lua_host.rs (install_panels)",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "clipboard.read",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "clipboard.set in lua_host.rs",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "clipboard.write",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "clipboard.set in lua_host.rs",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "output.line",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "handle.set in lua_host.rs (the channel handle dropterm.output returns)",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "output.clear",
        group: VocabGroup::NestedCall,
        pin: VocabPin::Pinned {
            source: "handle.set in lua_host.rs (the channel handle dropterm.output returns)",
        },
        grammar: None,
        note: None,
    },
    // ── Container words (decision 9: advisory — the legal set is open) ──
    VocabRow {
        name: "right-rail",
        group: VocabGroup::ContainerWord,
        pin: VocabPin::Advisory {
            reason: "runtime word: a panel_view container may name any standing band id beside the two rail words, so the legal set is not mechanically closed — the lint warns, never errors (the word itself is const-backed: lua_host::RIGHT_RAIL)",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "left-rail",
        group: VocabGroup::ContainerWord,
        pin: VocabPin::Advisory {
            reason: "runtime word: a panel_view container may name any standing band id beside the two rail words, so the legal set is not mechanically closed — the lint warns, never errors (the word itself is const-backed: lua_host::LEFT_RAIL)",
        },
        grammar: None,
        note: None,
    },
    VocabRow {
        name: "chips",
        group: VocabGroup::ContainerWord,
        pin: VocabPin::Advisory {
            reason: "runtime word: the chips band id (the embedded core-chips manifest declares it), but a container may name any standing band id — the lint warns, never errors (the band id is const-backed: plugins_manifest::CHIPS_BAND_ID)",
        },
        grammar: None,
        note: None,
    },
    // ── Id grammar ──
    VocabRow {
        name: "lowercase-slug",
        group: VocabGroup::IdGrammar,
        pin: VocabPin::Pinned {
            source: "keybinds::valid_command_name and keybinds::MAX_COMMAND_NAME_LEN",
        },
        grammar: Some(
            "lowercase letters, digits, hyphens; at least one character, at most MAX_COMMAND_NAME_LEN (64) — one rule for plugin, command, band, panel, and profile ids",
        ),
        note: None,
    },
    VocabRow {
        name: "tab-strip",
        group: VocabGroup::IdGrammar,
        pin: VocabPin::Pinned {
            source: "plugins_manifest::SHELL_BAND_ID",
        },
        grammar: None,
        note: Some("reserved: the shell's own band id — a manifest band may not take it"),
    },
];

/// Every row of the vocabulary, in declaration order (the chunk's
/// inventory order, group by group).
pub fn rows() -> &'static [VocabRow] {
    ROWS
}

/// The row naming `name` inside `group`, or `None` when the group
/// holds no such name. Group-scoped on purpose: a few names (`id`,
/// `name`, `description`, …) are legal in several groups — each such
/// row cross-references its siblings on its note — so a bare
/// by-name lookup would be ambiguous.
pub fn row_in(group: VocabGroup, name: &str) -> Option<&'static VocabRow> {
    ROWS.iter()
        .find(|row| row.group == group && row.name == name)
}

/// Every row of one group, in declaration order.
pub fn rows_in(group: VocabGroup) -> impl Iterator<Item = &'static VocabRow> {
    ROWS.iter().filter(move |row| row.group == group)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every group of the chunk's inventory carries at least one
    /// row: a group added to the enum without rows, or a group whose
    /// rows were trimmed away, fails here.
    #[test]
    fn vocabulary_groups_all_have_rows() {
        let groups = [
            VocabGroup::ManifestKey,
            VocabGroup::CommandKey,
            VocabGroup::SettingRowKey,
            VocabGroup::SettingKind,
            VocabGroup::ProfileKey,
            VocabGroup::BandKey,
            VocabGroup::EdgeWord,
            VocabGroup::PanelKey,
            VocabGroup::SummonWord,
            VocabGroup::MenuRowKey,
            VocabGroup::WhenWord,
            VocabGroup::TabMenuRowKey,
            VocabGroup::PermissionSlug,
            VocabGroup::ActivationToken,
            VocabGroup::StyleRuleKey,
            VocabGroup::TerminalEvent,
            VocabGroup::BusEvent,
            VocabGroup::ModuleName,
            VocabGroup::NestedCall,
            VocabGroup::ContainerWord,
            VocabGroup::IdGrammar,
        ];
        for group in groups {
            let count = rows_in(group).count();
            assert!(
                count > 0,
                "group {group:?} holds no rows — the inventory demands every group be carried"
            );
        }
    }

    /// A name may not appear twice in one group: the group is the
    /// lint's unit of check, and a duplicate row would make the
    /// check ambiguous. Cross-group repeats are legal and
    /// cross-referenced on the rows' notes instead.
    #[test]
    fn vocabulary_names_are_unique_within_a_group() {
        for group in [
            VocabGroup::ManifestKey,
            VocabGroup::CommandKey,
            VocabGroup::SettingRowKey,
            VocabGroup::SettingKind,
            VocabGroup::ProfileKey,
            VocabGroup::BandKey,
            VocabGroup::EdgeWord,
            VocabGroup::PanelKey,
            VocabGroup::SummonWord,
            VocabGroup::MenuRowKey,
            VocabGroup::WhenWord,
            VocabGroup::TabMenuRowKey,
            VocabGroup::PermissionSlug,
            VocabGroup::ActivationToken,
            VocabGroup::StyleRuleKey,
            VocabGroup::TerminalEvent,
            VocabGroup::BusEvent,
            VocabGroup::ModuleName,
            VocabGroup::NestedCall,
            VocabGroup::ContainerWord,
            VocabGroup::IdGrammar,
        ] {
            let names: Vec<_> = rows_in(group).map(|row| row.name).collect();
            let mut unique = names.clone();
            unique.sort_unstable();
            unique.dedup();
            assert_eq!(
                unique.len(),
                names.len(),
                "group {group:?} repeats a name: {names:?}"
            );
        }
    }

    /// Zero rows with an empty grounding: a pinned row names its
    /// source, an advisory row names its why-not-pinnable reason
    /// (the chunk's Task 4 criterion).
    #[test]
    fn vocabulary_rows_all_ground_themselves() {
        for row in rows() {
            match row.pin {
                VocabPin::Pinned { source } => {
                    assert!(
                        !source.trim().is_empty(),
                        "row {} ({:?}) pins an empty source",
                        row.name,
                        row.group
                    );
                }
                VocabPin::Advisory { reason } => {
                    assert!(
                        !reason.trim().is_empty(),
                        "row {} ({:?}) is advisory with an empty reason",
                        row.name,
                        row.group
                    );
                }
            }
        }
    }

    /// The counts the chunk's inventory states: eleven manifest keys,
    /// six setting kinds, two tab-menu-row keys, twelve terminal events,
    /// twenty-one module names. A row added or dropped in these groups fails
    /// here before any consumer pin can.
    #[test]
    fn vocabulary_counts_pin_the_chunk_inventory() {
        let count = |group| rows_in(group).count();
        assert_eq!(count(VocabGroup::ManifestKey), 11, "manifest keys");
        assert_eq!(count(VocabGroup::CommandKey), 2, "command keys");
        assert_eq!(count(VocabGroup::SettingRowKey), 6, "setting-row keys");
        assert_eq!(count(VocabGroup::SettingKind), 6, "setting kinds");
        assert_eq!(count(VocabGroup::ProfileKey), 8, "profile keys");
        assert_eq!(count(VocabGroup::BandKey), 2, "band keys");
        assert_eq!(count(VocabGroup::EdgeWord), 3, "edge words");
        assert_eq!(count(VocabGroup::PanelKey), 3, "panel keys");
        assert_eq!(count(VocabGroup::SummonWord), 2, "summon words");
        assert_eq!(count(VocabGroup::MenuRowKey), 3, "menu-row keys");
        assert_eq!(count(VocabGroup::WhenWord), 2, "when words");
        assert_eq!(count(VocabGroup::TabMenuRowKey), 2, "tab-menu-row keys");
        assert_eq!(count(VocabGroup::PermissionSlug), 2, "permission slugs");
        assert_eq!(count(VocabGroup::ActivationToken), 3, "activation tokens");
        assert_eq!(count(VocabGroup::StyleRuleKey), 2, "style-rule keys");
        assert_eq!(count(VocabGroup::TerminalEvent), 12, "terminal events");
        assert_eq!(count(VocabGroup::BusEvent), 3, "other bus events");
        assert_eq!(count(VocabGroup::ModuleName), 21, "module names");
        assert_eq!(count(VocabGroup::NestedCall), 21, "nested calls");
        assert_eq!(count(VocabGroup::ContainerWord), 3, "container words");
        assert_eq!(count(VocabGroup::IdGrammar), 2, "id grammar rows");
    }

    /// Only names with a grammar carry one: the four `id` keys by
    /// reference to the slug rule, the derived `on_command:<id>`
    /// prefix by its own prefix grammar, and the id-grammar row by
    /// the rule itself. A grammar appearing on any other row — or
    /// one of these losing it — fails here.
    #[test]
    fn vocabulary_grammar_rows_are_exactly_the_derived_names() {
        let with_grammar: Vec<_> = rows()
            .iter()
            .filter(|row| row.grammar.is_some())
            .map(|row| row.name)
            .collect();
        assert_eq!(
            with_grammar,
            ["id", "id", "id", "id", "on_command:<id>", "lowercase-slug"],
            "the id keys, the derived activation prefix, and the slug rule — only they carry a grammar"
        );
        let prefix = row_in(VocabGroup::ActivationToken, "on_command:<id>")
            .expect("the derived activation prefix is a row");
        assert!(
            prefix.grammar.unwrap_or_default().contains("on_command:"),
            "the prefix grammar names the prefix itself"
        );
    }

    /// The retired status segment is recorded so no downstream
    /// artifact documents it as live (the chunk's Task 4 demand):
    /// the row is pinned — the runtime still registers it — and its
    /// note carries the retirement.
    #[test]
    fn vocabulary_status_segment_row_is_marked_retired() {
        let row = row_in(VocabGroup::ModuleName, "status_segment")
            .expect("status_segment stays a module name row");
        assert!(
            matches!(row.pin, VocabPin::Pinned { .. }),
            "status_segment is mechanically pinned (module.set)"
        );
        let note = row.note.expect("status_segment carries a note");
        assert!(
            note.contains("retired"),
            "the note records the retirement: {note}"
        );
    }

    /// The advisory rows are exactly the three container words, and
    /// the module doc names decision 9 and lists them by name (the
    /// chunk's Task 4 criterion): the doc is the contract statement
    /// every artifact reads first.
    #[test]
    fn vocabulary_doc_comment_names_decision_9_and_the_advisory_rows() {
        let advisory: Vec<_> = rows()
            .iter()
            .filter(|row| matches!(row.pin, VocabPin::Advisory { .. }))
            .map(|row| row.name)
            .collect();
        assert_eq!(
            advisory,
            ["right-rail", "left-rail", "chips"],
            "the advisory rows are the three container words"
        );

        let source = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/core/plugins_vocabulary.rs"
        ))
        .expect("read the module's own source");
        let doc: String = source
            .lines()
            .filter(|line| line.starts_with("//!"))
            .collect();
        assert!(doc.contains("decision 9"), "the doc names decision 9");
        assert!(
            doc.contains("advisory") && doc.contains("never errors"),
            "the doc states the lint contract: advisory warns, never errors"
        );
        assert!(
            doc.contains("on(<event>)"),
            "the doc states on(<event>) never errors"
        );
        for name in advisory {
            assert!(
                doc.contains(name),
                "the doc lists the advisory row `{name}` by name"
            );
        }
    }
}

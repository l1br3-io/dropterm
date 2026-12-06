// SPDX-License-Identifier: GPL-3.0-only

//! the shell's look: the theme resolution, the appearance stages, the tick's apply points

use std::collections::BTreeMap;

use dropterm::core::profile::{
    Profile, effective_bell_notification, effective_close_confirmation, effective_font_name,
    effective_opacity, find,
};

use gpui_component::ActiveTheme as _;

use super::{App, Context, DropTermConfig, Entity, Shell, SpecsTable, TabId, TerminalPane};

/// One resolved scheme apply (gpui-theme Task 2): everything the
/// generator and the pane read from a config — the glue chain's name,
/// mode, and colors in one value, resolved at the echo so the tick's
/// apply is pure application.
pub struct ResolvedTheme {
    pub(super) name: String,
    pub(super) dark: bool,
    pub(crate) colors: alacritty_terminal::term::color::Colors,
}

/// A comparable copy of a resolved [`ResolvedTheme::colors`] for the
/// theme identity: `Colors` itself derives no `PartialEq`, so the
/// identity carries the slot-for-slot copy instead (built once per
/// resolution, compared without allocation).
pub type ThemeColors =
    [Option<alacritty_terminal::vte::ansi::Rgb>; alacritty_terminal::term::color::COUNT];

/// Copy a resolved palette slot for slot — the identity's colors arm.
pub(super) fn theme_colors(colors: &alacritty_terminal::term::color::Colors) -> ThemeColors {
    let mut slots = [None; alacritty_terminal::term::color::COUNT];
    for (slot, cell) in slots.iter_mut().enumerate() {
        *cell = colors[slot];
    }
    slots
}

/// Resolve a config's theme (gpui-theme Task 2): the same glue chain
/// the pane's [`view::boot_colors`] runs — `System` follows the real
/// OS mode the system-mode cell holds (theme-defaults td-2) — plus
/// the scheme name and mode [`crate::theme_gen`] wants. The user
/// schemes ride in from the shell's holder (theme-files F2): a
/// stored user-scheme name resolves through them here exactly as at
/// every pane spawn.
pub fn resolve_theme(
    config: &DropTermConfig,
    user_schemes: &[dropterm::core::theme_files::UserScheme],
) -> ResolvedTheme {
    let dark = dropterm::core::theme_glue::effective_is_dark(
        config.theme_preference,
        dropterm::core::system_mode::is_dark(),
    );
    ResolvedTheme {
        name: dropterm::core::profile::effective_scheme_name(
            None,
            &config.color_scheme_dark,
            &config.color_scheme_light,
            dark,
            user_schemes,
        )
        .to_string(),
        dark,
        colors: dropterm::core::theme_glue::effective_colors(config, None, dark, user_schemes),
    }
}

/// The applied-theme identity a config resolves to (gpui-theme Task
/// 2's change detector): scheme name plus mode — plus the resolved
/// palette (theme-files F2): a user scheme file edited in place, or
/// deleted and falling back, keeps its name and mode, so the colors
/// must carry the change or the stage/apply machine would swallow
/// it. A config echo whose identity matches the applied one
/// re-themes nothing; geometry-only edits never touch the theme path.
pub(super) fn theme_identity(theme: &ResolvedTheme) -> (String, bool, ThemeColors) {
    (theme.name.clone(), theme.dark, theme_colors(&theme.colors))
}

/// Apply a resolved theme through C4's sanctioned route (gpui-theme
/// Task 2): generated JSON → `from_value::<ThemeConfig>` →
/// `Theme::update(apply_config)` — the `#[non_exhaustive]` struct's
/// one sanctioned construction. Requires `gpui_component::init` (the
/// theme global the Kit's surfaces read); logs the token read-back
/// the walks evidence.
pub(super) fn apply_resolved_theme(cx: &mut App, theme: &ResolvedTheme) {
    let json = crate::theme_gen::kit_theme_json(&theme.colors, &theme.name, theme.dark);
    let config: gpui_component::ThemeConfig = serde_json::from_value(json)
        .expect("the generated theme parses — pinned by theme_gen's own tests");
    gpui_component::Theme::update(cx, |t| {
        t.apply_config(&std::rc::Rc::new(config));
        // The Kit's window frame token: `window_border` paints the
        // WindowBorder wrapper's 1 px frame at the window bounds —
        // static while the drawer slides (the slide's canvas rule,
        // fifth walk). Neutralized here so the frame the eye follows
        // is the drawer's own, painted inside the band where it rides
        // the slide; the token is window chrome, not scheme color, so
        // the override lives on the apply route, not the generator.
        t.window_border = gpui::transparent_black();
    });
    let applied = cx.theme();
    println!(
        "dropterm: theme applied ({}, {}) — tokens: background {:?} primary {:?} \
         foreground {:?}",
        theme.name,
        if theme.dark { "dark" } else { "light" },
        applied.background,
        applied.primary,
        applied.foreground,
    );
}

/// The boot-time apply (gpui-theme Task 2): resolve the config's
/// theme and apply it before any window opens — also the kill
/// check's entry onto the same route, so its chrome evidences the
/// real path.
// Its callers are the walk harness, Linux's, and the tests (windows-build, W8).
#[cfg(any(target_os = "linux", test))]
pub fn apply_kit_theme(
    cx: &mut App,
    config: &DropTermConfig,
    user_schemes: &[dropterm::core::theme_files::UserScheme],
) {
    apply_resolved_theme(cx, &resolve_theme(config, user_schemes));
}

impl Shell {
    /// The appearance stages of the config echo — a scheme edit's
    /// re-theme (gpui-theme Task 2, the `stage_theme_if_changed`
    /// funnel shared with the system-mode flip), then the live
    /// opacity, font, and profile passes: each compares the fresh
    /// snapshot against what the panes render and stages the fleet
    /// retune on the tick's apply point (the theme's own stage/apply
    /// split — the alpha, family, and scheme are baked into each
    /// pane's skin at spawn). The raw stored values compare;
    /// resolution against the held fonts happens once at the apply.
    pub(super) fn stage_appearance_edits(
        &mut self,
        config: &DropTermConfig,
        profiles_changed: bool,
    ) {
        self.stage_theme_if_changed(config);
        if config.opacity != self.rendered_opacity {
            println!(
                "dropterm: opacity {} -> {} (the panes retune on the tick)",
                self.rendered_opacity, config.opacity
            );
            self.pending_opacity = Some(config.opacity);
        }
        if config.font_name != self.rendered_font_family {
            println!(
                "dropterm: font {:?} -> {:?} (the panes retune on the tick)",
                self.rendered_font_family, config.font_name
            );
            self.pending_font_family = Some(config.font_name.clone());
        }
        if profiles_changed {
            println!(
                "dropterm: profiles changed -> the appearance pass is armed \
                 (the panes retune on the tick)"
            );
            self.pending_theme = true;
            self.pending_opacity = Some(config.opacity);
            self.pending_font_family = Some(config.font_name.clone());
        }
    }

    /// Stage a re-theme when the config's theme identity changed —
    /// the one funnel a config echo and a system-mode flip share
    /// (theme-defaults td-2; the tick's apply point consumes the
    /// staged theme). The identity compare absorbs echoes (an
    /// unchanged scheme is not a re-theme) and keeps geometry-only
    /// edits off the theme path.
    pub(super) fn stage_theme_if_changed(&mut self, config: &DropTermConfig) {
        let resolved = resolve_theme(config, &self.user_schemes);
        let identity = theme_identity(&resolved);
        if identity != self.theme {
            println!(
                "dropterm: theme change -> {} ({})",
                resolved.name,
                if resolved.dark { "dark" } else { "light" }
            );
            self.theme = identity;
            self.pending_theme = true;
        }
    }

    /// The colors the theme pass hands the tab `id`'s pane: the spawn
    /// chain verbatim ([`view::PaneRequest::for_command`]), so a tab
    /// recolors into what a respawn would give it. A plain tab and a
    /// dangling id resolve the global, as at spawn.
    pub(super) fn colors_of_tab(
        &self,
        id: TabId,
        is_dark: bool,
    ) -> alacritty_terminal::term::color::Colors {
        dropterm::core::theme_glue::effective_colors(
            &self.config,
            self.profile_of_tab(id),
            is_dark,
            &self.user_schemes,
        )
    }

    /// The colors the theme pass re-skins the tab `id`'s pane with,
    /// given the palette it holds now: `None` when the pane already
    /// renders its own resolution, so an armed pass (a neighbor's
    /// scheme edit, an OS flip) never re-skins an unchanged pane.
    pub(super) fn retheme_for(
        &self,
        id: TabId,
        is_dark: bool,
        holding: &alacritty_terminal::term::color::Colors,
    ) -> Option<alacritty_terminal::term::color::Colors> {
        let colors = self.colors_of_tab(id, is_dark);
        (theme_colors(holding) != theme_colors(&colors)).then_some(colors)
    }

    /// The tick's theme apply point (gpui-theme Task 2): the Kit's
    /// tokens resolve once from the global, and every pane's colors
    /// through its own tab's profile, applied here where the App
    /// context lives, before the frame the tick's own notify asks for,
    /// so a scheme or profile edit lands without a restart.
    pub(super) fn apply_pending_theme(&mut self, cx: &mut Context<Self>) {
        if !self.pending_theme {
            return;
        }
        self.pending_theme = false;
        let theme = resolve_theme(&self.config, &self.user_schemes);
        apply_resolved_theme(cx, &theme);
        // Every pane re-themes on its own tab's resolution (gpui-tabs:
        // the panes are a fleet now).
        for (id, pane) in &self.panes {
            let Some(colors) = self.retheme_for(*id, theme.dark, pane.read(cx).colors()) else {
                continue;
            };
            pane.update(cx, |pane, cx| pane.retheme(&colors, cx));
        }
    }

    /// The opacity the fleet pass hands the tab `id`'s pane: the
    /// profile's override, else the global, so a profile's pane keeps
    /// its own opacity while a global edit reaches the panes following
    /// the global. A plain tab and a dangling id resolve the global.
    pub(super) fn opacity_of_tab(&self, id: TabId) -> u8 {
        effective_opacity(self.profile_of_tab(id), self.config.opacity)
    }

    /// The `font_name` the fleet pass hands the tab `id`'s pane: the
    /// stored name, the profile's override else the global, resolved
    /// against the held fonts at the pass. A plain tab and a dangling
    /// id resolve the global.
    pub(super) fn font_name_of_tab(&self, id: TabId) -> &str {
        effective_font_name(self.profile_of_tab(id), &self.config.font_name)
    }

    /// The tick's opacity apply point (the live-opacity fix): every
    /// pane's skin retunes before the next frame, so a drawer slider
    /// or a hand edit lands on the running terminal without a
    /// restart. Each pane takes its own tab's resolution through
    /// [`Self::opacity_of_tab`]. Idempotent for panes that already
    /// carry the value (a tab spawned between the echo and this pass
    /// read the rewritten config at its own boot).
    pub(super) fn apply_pending_opacity(&mut self, cx: &mut Context<Self>) {
        let Some(global) = self.pending_opacity.take() else {
            return;
        };
        for (id, pane) in &self.panes {
            let opacity = self.opacity_of_tab(*id);
            pane.update(cx, |pane, cx| pane.set_opacity(opacity, cx));
        }
        self.rendered_opacity = global;
    }

    /// Every standing pane takes the config's effective chords (keybind-clear
    /// KC5): a pane's map is the copy it booted with, so a cleared,
    /// rebound, or reverted action reaches an open tab only when the
    /// fleet is handed the new one. The map is built once.
    pub(super) fn hand_the_fleet_its_binds(&mut self, cx: &mut Context<Self>) {
        let binds = crate::terminal::input::effective_key_binds(&self.config.custom_key_binds);
        for pane in self.panes.values() {
            pane.update(cx, |pane, _| pane.set_binds(binds.clone()));
        }
    }

    /// The tick's key-map apply point: the echo stages the flag in
    /// `apply_config_reload`, which has no context, and this pass hands
    /// the fleet the map before the next frame. A Settings write hands
    /// its own map at once (KC6), so its echo stages nothing.
    pub(super) fn apply_pending_binds(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.pending_binds) {
            self.hand_the_fleet_its_binds(cx);
        }
    }

    /// The tick's background apply point (pane-background): every
    /// pane resolves against its own tab's effective opacity and
    /// takes the hand, `set_background` being a no-op for a pane
    /// already carrying it — so a changed path, mode or image
    /// opacity, a profile opacity edit, and a cleared path all land
    /// on the next tick, and an idle tick repaints nothing. Nothing
    /// is staged: the state is the path-keyed cache's own, and the
    /// resolution is the one [`crate::terminal::backdrop`] door.
    pub(super) fn reconcile_backdrops(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.config.background_image.as_ref() else {
            // The cleared path: every pane's hand is `None`, a no-op
            // for a pane already flat.
            for pane in self.panes.values() {
                pane.update(cx, |pane, cx| pane.set_background(None, cx));
            }
            return;
        };
        let mode = self.config.background_image_mode;
        let show = self.config.background_image_opacity;
        for (id, pane) in &self.panes {
            let opacity = self.opacity_of_tab(*id);
            let backdrop = crate::terminal::backdrop::resolve(path, mode, show, opacity);
            pane.update(cx, |pane, cx| pane.set_background(backdrop, cx));
        }
    }

    /// The tick's scrollbar apply point (terminal-scrollbar spec):
    /// every pane's strip stands or leaves before the next frame, so
    /// a drawer switch or a hand edit lands on the running terminal
    /// without a restart — the grid reflowing to the new width, one
    /// resize. The flag is global (no per-tab seam, unlike opacity or
    /// the font), so the whole fleet takes the config's value;
    /// `set_scrollbar` is a no-op for a pane already carrying it, and
    /// an idle tick repaints nothing. Nothing is staged: the config
    /// echo's swap is the whole story, this pass only hands it over.
    pub(super) fn reconcile_scrollbars(&mut self, cx: &mut Context<Self>) {
        let visible = self.config.scrollbar_visible;
        for pane in self.panes.values() {
            pane.update(cx, |pane, cx| pane.set_scrollbar(visible, cx));
        }
    }

    /// The tick's font apply point (the live-font fix): every pane's
    /// skin and engine and the band's font retune before the next
    /// frame, so a drawer picker pick or a hand edit lands on the
    /// running terminal without a restart. Each pane takes its own
    /// tab's configured name through [`Self::font_name_of_tab`], and
    /// each distinct name resolves against the held fonts once; the
    /// band keeps the global's family. Idempotent for panes that
    /// already carry the resolution (a tab spawned between the echo
    /// and this pass read the rewritten config at its own boot; the
    /// engine's change gate skips the re-measure).
    pub(super) fn apply_pending_font(&mut self, cx: &mut Context<Self>) {
        let Some(configured) = self.pending_font_family.take() else {
            return;
        };
        // The pass retunes panes inside the loop, so the resolution
        // holds the text system by its handle rather than the
        // context's borrow.
        let text_system = cx.text_system().clone();
        let resolve = |name: &str| {
            let wanted = name.trim();
            crate::terminal::host::resolve_family(
                &text_system,
                (!wanted.is_empty()).then_some(wanted),
            )
        };
        let global = resolve(&configured);
        // The panes group by their configured name so a family the
        // fleet shares resolves once, never once per pane.
        let mut wearers: BTreeMap<&str, Vec<&Entity<TerminalPane>>> = BTreeMap::new();
        for (id, pane) in &self.panes {
            wearers
                .entry(self.font_name_of_tab(*id))
                .or_default()
                .push(pane);
        }
        for (name, panes) in &wearers {
            let family = resolve(name);
            for pane in panes {
                pane.update(cx, |pane, cx| pane.set_font_family(&family, cx));
            }
        }
        self.band_font.family = global.into();
        self.rendered_font_family = configured;
    }

    /// The profile the tab `id` runs under, resolved from the live
    /// config at the call: `None` for a plain tab and for a recorded
    /// id the list no longer carries (deleted, or hand-edited away)
    /// alike, so both take the global set. Nothing is baked at spawn,
    /// so a profile edit holds from the next options pass.
    pub(super) fn profile_of_tab(&self, id: TabId) -> Option<&Profile> {
        find(&self.config.profiles, self.tabs.profile_id_of(id)?)
    }

    /// The options the completion pass hands the tab `id`'s pane: the
    /// live config and the landed table through the tab's own profile
    /// ([`Self::profile_of_tab`]), so a profile edit lands on that
    /// profile's panes and leaves every other pane on the global.
    pub(super) fn pane_options_for(
        &self,
        id: TabId,
        table: &SpecsTable,
    ) -> dropterm::core::terminal::TerminalOptions {
        crate::terminal::suggest::pane_options(&self.config, Some(table), self.profile_of_tab(id))
    }

    /// The close-confirmation key the tab `id` closes under: its
    /// profile's override, else the global, read at each close request
    /// so a profile edit holds from the very next close. Both close
    /// gates, the front door and the windowless remote arm, hand it to
    /// the pure confirm gate; a plain tab and a dangling id are the
    /// global.
    pub(super) fn close_confirmation_of_tab(&self, id: TabId) -> bool {
        effective_close_confirmation(
            self.profile_of_tab(id),
            self.config.close_confirmation_enabled,
        )
    }

    /// The bell-notification key the tab `id` rings under: its
    /// profile's override, else the global, read at the bell so a
    /// profile edit holds from the very next bell. A plain tab and a
    /// dangling id are the global.
    pub(super) fn bell_notification_of_tab(&self, id: TabId) -> bool {
        effective_bell_notification(
            self.profile_of_tab(id),
            self.config.bell_notification_enabled,
        )
    }
}

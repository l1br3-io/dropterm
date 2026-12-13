// SPDX-License-Identifier: GPL-3.0-only

//! the shell's look: the theme resolution, the appearance stages, the tick's apply points

use std::collections::BTreeMap;

use alacritty_terminal::vte::ansi::NamedColor;
use dropterm::core::profile::{
    Profile, effective_bell_notification, effective_close_confirmation, effective_font_name,
    effective_opacity, find,
};

use gpui_component::ActiveTheme as _;

use super::{
    App, Context, DropTermConfig, Entity, Shell, SpecsTable, TabId, TerminalPane, tab_bar,
};

/// One resolved scheme: everything [`crate::theme_gen`] reads for one
/// apply (the scheme's name, the mode the Kit takes, and the palette),
/// resolved before the apply so the apply is pure application.
pub struct ResolvedTheme {
    pub(super) name: String,
    /// The mode handed to the Kit. A tab following the global pair
    /// takes the OS mode; a profile's own scheme is mode-independent
    /// and takes its palette's.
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

/// The mode the global pair resolves in right now: the config's
/// preference over the system-mode cell. Every pane and every global
/// pick reads it. A profile's own scheme does not follow it, so the
/// chrome's mode and this one can differ.
pub(super) fn global_is_dark(config: &DropTermConfig) -> bool {
    dropterm::core::theme_glue::effective_is_dark(
        config.theme_preference,
        dropterm::core::system_mode::is_dark(),
    )
}

/// Whether a palette is dark, by its background's luminance on the
/// strip's own 0.5 split ([`tab_bar::strip_pair`]), so the Kit's mode
/// and the strip's ink never disagree. A palette with no background
/// reads dark, the drawer's default for no scheme.
fn palette_is_dark(colors: &alacritty_terminal::term::color::Colors) -> bool {
    colors[NamedColor::Background].is_some_and(|rgb| {
        tab_bar::relative_luminance(
            f32::from(rgb.r) / 255.,
            f32::from(rgb.g) / 255.,
            f32::from(rgb.b) / 255.,
        ) <= 0.5
    })
}

/// Resolve the theme the chrome wears while the tab under `profile`
/// is active: the same glue chain the pane boots through
/// ([`view::PaneRequest::for_command`], `System` following the real
/// OS mode the system-mode cell holds). The scheme is the profile's
/// own pick, else the global pair for the OS mode; the mode is the OS
/// mode, unless the pick is the profile's own, and then it is the
/// palette's. The user schemes ride in from the shell's holder: a
/// stored user-scheme name resolves through them here exactly as at
/// every pane spawn.
pub(super) fn resolve_tab_theme(
    config: &DropTermConfig,
    profile: Option<&Profile>,
    user_schemes: &[dropterm::core::theme_files::UserScheme],
) -> ResolvedTheme {
    let is_dark = global_is_dark(config);
    let colors =
        dropterm::core::theme_glue::effective_colors(config, profile, is_dark, user_schemes);
    ResolvedTheme {
        name: dropterm::core::profile::effective_scheme_name(
            profile,
            &config.color_scheme_dark,
            &config.color_scheme_light,
            is_dark,
            user_schemes,
        )
        .to_string(),
        dark: if dropterm::core::profile::pinned_scheme_name(profile, user_schemes).is_some() {
            palette_is_dark(&colors)
        } else {
            is_dark
        },
        colors,
    }
}

/// Resolve a config's global theme: [`resolve_tab_theme`] for a tab
/// that follows the global pair, what the chrome wears when no
/// profile's tab is active.
pub fn resolve_theme(
    config: &DropTermConfig,
    user_schemes: &[dropterm::core::theme_files::UserScheme],
) -> ResolvedTheme {
    resolve_tab_theme(config, None, user_schemes)
}

/// The applied-theme identity a config resolves to (the change
/// detector): scheme name plus mode, plus the resolved palette,
/// because a user scheme file edited in place (or deleted and
/// falling back) keeps its name and mode, so the colors must carry
/// the change or the stage/apply machine would swallow it. A config
/// echo whose identity matches the applied one re-themes nothing;
/// geometry-only edits never touch the theme path.
pub(super) fn theme_identity(theme: &ResolvedTheme) -> (String, bool, ThemeColors) {
    (theme.name.clone(), theme.dark, theme_colors(&theme.colors))
}

/// Apply a resolved theme through the sanctioned route: generated
/// JSON, `from_value::<ThemeConfig>`, then `Theme::update(apply_config)`,
/// the `#[non_exhaustive]` struct's one sanctioned construction.
/// Requires `gpui_component::init` (the theme global the Kit's
/// surfaces read); logs the token read-back the walks evidence.
pub(super) fn apply_resolved_theme(cx: &mut App, theme: &ResolvedTheme) {
    let json = crate::theme_gen::kit_theme_json(&theme.colors, &theme.name, theme.dark);
    let config: gpui_component::ThemeConfig = serde_json::from_value(json)
        .expect("the generated theme parses — pinned by theme_gen's own tests");
    gpui_component::Theme::update(cx, |t| {
        t.apply_config(&std::rc::Rc::new(config));
        // The Kit's window frame token: `window_border` paints the
        // WindowBorder wrapper's 1 px frame at the window bounds,
        // static while the drawer slides (the slide's canvas rule).
        // Neutralized here so the frame the eye follows is the
        // drawer's own, painted inside the band where it rides the
        // slide; the token is window chrome, not scheme color, so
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

/// The boot-time apply: resolve the config's theme and apply it
/// before any window opens, and the kill check's entry onto the
/// same route, so its chrome evidences the real path.
// Its callers are the walk harness and its Linux tests.
#[cfg(target_os = "linux")]
pub fn apply_kit_theme(
    cx: &mut App,
    config: &DropTermConfig,
    user_schemes: &[dropterm::core::theme_files::UserScheme],
) {
    apply_resolved_theme(cx, &resolve_theme(config, user_schemes));
}

impl Shell {
    /// The appearance stages of the config echo: a scheme edit's
    /// re-theme (`stage_theme_if_changed`), then the live opacity,
    /// font, and profile passes. Each compares the fresh snapshot
    /// against what the panes render and stages the fleet retune on
    /// the tick's apply point (the theme's own stage/apply split: the
    /// alpha, family, and scheme are baked into each pane's skin at
    /// spawn). The raw stored values compare; resolution against the
    /// held fonts happens once at the apply.
    pub(super) fn stage_appearance_edits(
        &mut self,
        config: &DropTermConfig,
        profiles_changed: bool,
    ) {
        self.stage_theme_if_changed();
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

    /// Stage a re-theme when the theme the chrome would wear differs
    /// from the applied one: the config echo's funnel, whose staged
    /// theme the tick's apply point consumes. The identity compare
    /// absorbs echoes (an unchanged scheme is not a re-theme) and
    /// keeps geometry-only edits off the theme path. Nothing is
    /// recorded here: the applied identity moves where the theme is
    /// applied, in [`Self::follow_active_theme`].
    pub(super) fn stage_theme_if_changed(&mut self) {
        if theme_identity(&self.chrome_theme()) != self.theme {
            self.pending_theme = true;
        }
    }

    /// The one place the chrome takes a theme at runtime: the active
    /// tab's own, applied to the Kit's tokens and recorded as the
    /// applied identity. A theme that already is the applied one
    /// applies nothing, so every active-tab change can call this
    /// without cost to a fleet that stayed on one scheme. The call
    /// sites that change the active tab call it inside their own
    /// update, so the chrome and the newly showing pane land in one
    /// frame; the tick's apply point calls it for the config echo and
    /// the OS flip. Requires `gpui_component::init`.
    pub(super) fn follow_active_theme(&mut self, cx: &mut Context<Self>) {
        let theme = self.chrome_theme();
        let identity = theme_identity(&theme);
        if identity == self.theme {
            return;
        }
        println!(
            "dropterm: theme change -> {} ({})",
            theme.name,
            if theme.dark { "dark" } else { "light" }
        );
        self.theme = identity;
        apply_resolved_theme(cx, &theme);
    }

    /// The theme the chrome wears: the active tab's own, resolved
    /// from the live config at the call. The chrome is one surface
    /// every tab shares (the Kit's tokens, the strip, the bands, the
    /// rails, the dialogs), so it takes the scheme of the tab showing,
    /// through that tab's own profile exactly as its pane resolved it
    /// at spawn. An empty list, a plain tab, and a dangling id resolve
    /// the global.
    pub(crate) fn chrome_theme(&self) -> ResolvedTheme {
        resolve_tab_theme(
            &self.config,
            self.tabs.active_id().and_then(|id| self.profile_of_tab(id)),
            &self.user_schemes,
        )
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

    /// The tick's theme apply point: the chrome takes the active
    /// tab's theme through [`Self::follow_active_theme`], and every
    /// pane's colors re-resolve through its own tab's profile under
    /// the OS mode, applied here where the App context lives, before
    /// the frame the tick's own notify asks for, so a scheme edit, a
    /// profile edit, or an OS flip lands without a restart. An armed
    /// pass whose chrome did not move (another tab's profile edit, a
    /// flip under a profile's mode-independent scheme) still runs the
    /// panes, because every plain pane follows the OS mode whatever
    /// the active tab wears.
    pub(super) fn apply_pending_theme(&mut self, cx: &mut Context<Self>) {
        if !self.pending_theme {
            return;
        }
        self.pending_theme = false;
        self.follow_active_theme(cx);
        let is_dark = global_is_dark(&self.config);
        for (id, pane) in &self.panes {
            let Some(colors) = self.retheme_for(*id, is_dark, pane.read(cx).colors()) else {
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

    /// The tick's opacity apply point: every pane's skin retunes
    /// before the next frame, so a drawer slider or a hand edit
    /// lands on the running terminal without a restart. Each pane
    /// takes its own tab's resolution through
    /// [`Self::opacity_of_tab`]. Idempotent for panes that already
    /// carry the value (a tab spawned between the echo and this
    /// pass read the rewritten config at its own boot).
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

    /// Every standing pane takes the config's effective chords: a
    /// pane's map is the copy it booted with, so a cleared,
    /// rebound, or reverted action reaches an open tab only when
    /// the fleet is handed the new one. The map is built once.
    pub(super) fn hand_the_fleet_its_binds(&mut self, cx: &mut Context<Self>) {
        let binds = crate::terminal::input::effective_key_binds(&self.config.custom_key_binds);
        for pane in self.panes.values() {
            pane.update(cx, |pane, _| pane.set_binds(binds.clone()));
        }
    }

    /// The tick's key-map apply point: the echo stages the flag in
    /// `apply_config_reload`, which has no context, and this pass
    /// hands the fleet the map before the next frame. A Settings
    /// write hands its own map at once, so its echo stages nothing.
    pub(super) fn apply_pending_binds(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.pending_binds) {
            self.hand_the_fleet_its_binds(cx);
        }
    }

    /// The tick's background apply point: every pane resolves
    /// against its own tab's effective opacity and takes the hand,
    /// `set_background` being a no-op for a pane already carrying
    /// it, so a changed path, mode or image opacity, a profile
    /// opacity edit, and a cleared path all land on the next tick,
    /// and an idle tick repaints nothing. Nothing is staged: the
    /// state is the path-keyed cache's own, and the resolution is
    /// the one [`crate::terminal::backdrop`] door.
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

    /// The tick's scrollbar apply point: every pane's strip stands
    /// or leaves before the next frame, so a drawer switch or a
    /// hand edit lands on the running terminal without a restart,
    /// the grid reflowing to the new width, one resize. The flag is
    /// global (no per-tab seam, unlike opacity or the font), so the
    /// whole fleet takes the config's value; `set_scrollbar` is a
    /// no-op for a pane already carrying it, and an idle tick
    /// repaints nothing. Nothing is staged: the config echo's swap
    /// is the whole story, this pass only hands it over.
    pub(super) fn reconcile_scrollbars(&mut self, cx: &mut Context<Self>) {
        let visible = self.config.scrollbar_visible;
        for pane in self.panes.values() {
            pane.update(cx, |pane, cx| pane.set_scrollbar(visible, cx));
        }
    }

    /// The tick's font apply point: every pane's skin and engine
    /// and the band's font retune before the next frame, so a
    /// drawer picker pick or a hand edit lands on the running
    /// terminal without a restart. Each pane takes its own tab's
    /// configured name through [`Self::font_name_of_tab`], and each
    /// distinct name resolves against the held fonts once; the band
    /// keeps the global's family. Idempotent for panes that already
    /// carry the resolution (a tab spawned between the echo and
    /// this pass read the rewritten config at its own boot; the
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
    /// alike, so both take the global set. Nothing is baked at
    /// spawn, so a profile edit holds from the next options pass.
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

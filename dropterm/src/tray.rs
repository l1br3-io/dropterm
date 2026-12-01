// SPDX-License-Identifier: GPL-3.0-only

//! The tray port (the tray module, `SPEC-tray.md`): a
//! `StatusNotifierItem` presence's toolkit-neutral front. The menu
//! description types and the [`TrayBackend`] seam sit in the
//! portability plan's vocabulary beside `SurfaceBackend` and
//! `ControlTransport`; no platform type crosses the trait's surface.
//! The ksni SNI service (Task T3) is the shipping implementation, the
//! Phase 4/5 native trays arrive as further implementations, and the
//! headless [`RecordingTray`] is the second implementation the tests
//! drive (design rule 5's testing clause, the surface-intents
//! precedent). The trait lives `pub(crate)` in the bin — "traits
//! inside the binary, contracts outside it" — and moves to
//! `dropterm-platform` with the other seams when that crate lands.

use std::rc::Rc;
#[cfg(any(target_os = "linux", test))]
use std::sync::mpsc::Sender;

use gpui::prelude::*;
use gpui::{App, Context, FocusHandle, Styled, Window, div, px};
use gpui_component::ActiveTheme as _;
use gpui_component::IconName;
use gpui_component::Sizable as _;
use gpui_component::button::Button;
use gpui_component::{h_flex, v_flex};

use crate::app_shell::KeepKeyboard;

/// The tray menu's neutral vocabulary — no ksni types cross this
/// line. The render loop's verb queue is the one sink; the Phase 4/5
/// native trays implement the same enum against `tray-icon`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TrayAction {
    /// Same path as `dropterm toggle` (the SNI `Activate` signal and
    /// the menu item both land here).
    // The tray's backend half: Linux's, with the tests (windows-build, W8).
    #[cfg(any(target_os = "linux", test))]
    Toggle,
    /// Open the About card inside the terminal (about-popup spec,
    /// R1): the tray's About is a verb with a show in front of a
    /// hidden terminal, never a window open.
    // The tray's backend half: Linux's, with the tests (windows-build, W8).
    #[cfg(any(target_os = "linux", test))]
    About,
    /// The clean quit: session persisted, then the event loop ends.
    // The tray's backend half: Linux's, with the tests (windows-build, W8).
    #[cfg(any(target_os = "linux", test))]
    Quit,
}

impl TrayAction {
    /// The action's menu-item label, derived from the action so no
    /// label can drift from what activating it does.
    // The sidecar's menu alone reads it: Linux's (windows-build, W8).
    #[cfg(target_os = "linux")]
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Toggle => "Toggle",
            Self::About => "About",
            Self::Quit => "Quit",
        }
    }
}

/// The menu a backend presents: the item's title, its themed icon
/// name, and the actions in display order — an item IS its action, so
/// no label can drift from what activating it does.
// The tray's backend half: Linux's, with the tests (windows-build, W8).
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TrayMenu {
    /// The tray item's title and tooltip (the "(Dev)" suffix under
    /// `dev-identity`, so a dev and a release instance coexist in one
    /// tray).
    pub(crate) title: String,
    /// The themed icon name the installed hicolor set carries.
    pub(crate) icon: String,
    /// The menu items in display order.
    pub(crate) items: Vec<TrayAction>,
}

// The tray's backend half: Linux's, with the tests (windows-build, W8).
#[cfg(any(target_os = "linux", test))]
impl TrayMenu {
    /// The menu over `actions`, in display order: `title` names the
    /// tray item, `icon` the themed icon it shows.
    pub(crate) fn new(title: &str, icon: &str, actions: &[TrayAction]) -> Self {
        Self {
            title: title.to_string(),
            icon: icon.to_string(),
            items: actions.to_vec(),
        }
    }
}

/// What presenting the tray came to — the no-host degrade is data on
/// the same return path as registration, never a panic and never a
/// change to anything else (a desktop without a `StatusNotifierWatcher`
/// simply has no icon).
// The tray's backend half: Linux's, with the tests (windows-build, W8).
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TrayPresence {
    /// A host took the item; activations will flow into the sink.
    Registered,
    /// No `StatusNotifierWatcher` answered: no icon, no retry (the v1
    /// single attempt), one `dropterm:` log line at the spawn site.
    NoHost,
}

/// The tray port: present the menu for the process's lifetime.
/// Activations flow into `sink` — the channel is the only bridge, no
/// tray call ever rides the render thread — and the caller learns the
/// degrade outcome as data. Registration is process-lifetime: no
/// shutdown surface in v1 (the tray dies with the process).
// The tray's backend half: Linux's, with the tests (windows-build, W8).
#[cfg(any(target_os = "linux", test))]
pub(crate) trait TrayBackend {
    /// Presents `menu`, forwarding activations into `sink`.
    fn present(&self, menu: TrayMenu, sink: Sender<TrayAction>) -> TrayPresence;
}

/// The headless recording fake (design rule 5's testing clause, the
/// surface-intents recording-executor precedent): the second
/// [`TrayBackend`] implementation, standing in for a real tray host.
/// [`RecordingTray::with_host`] answers as a hosting desktop would;
/// [`RecordingTray::without_host`] degrades to
/// [`TrayPresence::NoHost`] as data. Everything presented is
/// recorded; [`RecordingTray::fire`] plays an activation into the
/// sink exactly as a host would deliver it.
#[cfg(test)]
pub(crate) struct RecordingTray {
    host: bool,
    presented: std::sync::Mutex<Option<TrayMenu>>,
    sink: std::sync::Mutex<Option<Sender<TrayAction>>>,
}

#[cfg(test)]
impl RecordingTray {
    /// A fake whose session carries a tray host: presenting
    /// registers.
    fn with_host() -> Self {
        Self::over(true)
    }

    /// A fake whose session carries no `StatusNotifierWatcher`:
    /// presenting degrades, as data.
    fn without_host() -> Self {
        Self::over(false)
    }

    /// The one constructor both scenarios share.
    fn over(host: bool) -> Self {
        Self {
            host,
            presented: std::sync::Mutex::new(None),
            sink: std::sync::Mutex::new(None),
        }
    }

    /// The menu last presented through the trait, if any.
    fn menu(&self) -> Option<TrayMenu> {
        self.presented
            .lock()
            .map_or(None, |presented| presented.clone())
    }

    /// Plays one activation into the sink, as a host delivers it. A
    /// closed receiver means the render loop is gone and the
    /// activation is moot either way.
    fn fire(&self, action: TrayAction) {
        if let Ok(sink) = self.sink.lock()
            && let Some(sink) = sink.as_ref()
        {
            let _ = sink.send(action);
        }
    }
}

/// The ksni-side delegate (Linux, tray Task T3): renders the shared
/// menu model as a `DBusMenu` and hands every activation to the sink —
/// no tray logic lives here, the model and the verbs are the tray
/// port's. The left click is the SNI `Activate` signal, the same
/// summon a `dropterm toggle` is.
#[cfg(target_os = "linux")]
struct KsniTray {
    menu: TrayMenu,
    sink: Sender<TrayAction>,
}

#[cfg(target_os = "linux")]
impl ksni::Tray for KsniTray {
    fn id(&self) -> String {
        dropterm::core::APP_ID.to_string()
    }

    fn title(&self) -> String {
        self.menu.title.clone()
    }

    fn icon_name(&self) -> String {
        self.menu.icon.clone()
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let _ = self.sink.send(TrayAction::Toggle);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        self.menu
            .items
            .iter()
            .map(|&action| {
                ksni::MenuItem::Standard(ksni::menu::StandardItem {
                    label: action.label().to_string(),
                    activate: Box::new(move |tray: &mut Self| {
                        let _ = tray.sink.send(action);
                    }),
                    ..ksni::menu::StandardItem::default()
                })
            })
            .collect()
    }
}

/// The SNI backend selector (Linux): presenting hands the menu to
/// ksni's blocking `TrayService`, which owns its own thread and D-Bus
/// connection for the process lifetime (the `dbus.rs` sidecar
/// pattern, no coupling with the control bus's zbus connection). The
/// returned handle is dropped on purpose — the service stays
/// registered until the process dies (no shutdown surface in v1).
#[cfg(target_os = "linux")]
struct Sni;

#[cfg(target_os = "linux")]
impl TrayBackend for Sni {
    fn present(&self, menu: TrayMenu, sink: Sender<TrayAction>) -> TrayPresence {
        use ksni::blocking::TrayMethods;

        // ksni 0.3's spawn registers synchronously before its service
        // thread starts, so the no-host degrade surfaces right here:
        // one line with the registration error's own detail, no
        // retry, nothing else — the outcome rides back as data.
        let tray = KsniTray { menu, sink };
        match tray.spawn() {
            Ok(_detached_for_the_process_lifetime) => TrayPresence::Registered,
            Err(err) => {
                eprintln!(
                    "dropterm: no tray host (registration failed: {err}); \
                     running without a tray icon"
                );
                TrayPresence::NoHost
            }
        }
    }
}

/// The Linux spawn site (tray Task T3): builds the `DropTerm` menu —
/// toggle, about, quit — presents it through the SNI backend beside
/// the control bus's spawn, and logs the registration evidence (the
/// no-host degrade line is the backend's own, printed where the
/// registration error's detail lives).
#[cfg(target_os = "linux")]
pub(crate) fn spawn_linux(sink: Sender<TrayAction>) -> TrayPresence {
    // The dev twin: the "(Dev)" title suffix (and the `.Dev` app id
    // the icon name carries) keeps a dev instance and a release
    // instance distinguishable in one tray; ksni's per-PID item
    // bus-name convention keeps the registrations distinct.
    let title = if cfg!(feature = "dev-identity") {
        "DropTerm (Dev)"
    } else {
        "DropTerm"
    };
    let menu = TrayMenu::new(
        title,
        dropterm::core::APP_ID,
        &[TrayAction::Toggle, TrayAction::About, TrayAction::Quit],
    );
    let presence = Sni.present(menu, sink);
    if matches!(presence, TrayPresence::Registered) {
        println!("dropterm: tray registered ({title})");
    }
    presence
}

#[cfg(test)]
impl TrayBackend for RecordingTray {
    fn present(&self, menu: TrayMenu, sink: Sender<TrayAction>) -> TrayPresence {
        *self
            .presented
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(menu);
        *self
            .sink
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(sink);
        if self.host {
            TrayPresence::Registered
        } else {
            TrayPresence::NoHost
        }
    }
}

// The About card's dismissal action (about-popup spec, R2): Escape
// closes the card through its own context binding, the desktop's
// close gesture's seat rule.
gpui::actions!(dropterm_gpui, [AboutDismiss]);

/// The card's key claims (about-popup spec, R2; the dialog's
/// `bind_dialog_keys` shape), registered once beside the Kit init:
/// the Kit window root binds Tab to its focus traversal, so an
/// unclaimed Tab walks the keyboard off the card, and Escape rides
/// the dismissal action instead of reaching the pane beneath.
pub(crate) fn bind_about_keys(cx: &mut App) {
    cx.bind_keys([
        gpui::KeyBinding::new("tab", KeepKeyboard, Some("about")),
        gpui::KeyBinding::new("shift-tab", KeepKeyboard, Some("about")),
        gpui::KeyBinding::new("escape", AboutDismiss, Some("about")),
    ]);
}

/// The card's close report (about-popup PAB1): the view asks, the
/// shell owns the state, so every close door hands this one callback.
type CloseReport = Rc<dyn Fn(&mut Window, &mut App)>;

/// The About card's view (about-popup spec, R1, over tray Task T4):
/// the app's identity rows — heading, version, description, the
/// support link, the config path, the license — centered over a
/// dimmed terminal under a header that carries the close. The content
/// is unchanged (R4); the fields are the content the component test
/// asserts, and the link row is the one interactive element beside
/// the close.
pub(crate) struct AboutView {
    heading: &'static str,
    version: &'static str,
    description: &'static str,
    support_url: &'static str,
    config_path: std::path::PathBuf,
    license: &'static str,
    on_close: CloseReport,
    /// The card's keyboard anchor (about-popup R5): the root tracks
    /// it, the shell's top-popup rules answer it.
    pub(crate) focus: FocusHandle,
    /// The first paint's latch (the dialog slot's repair): focus at
    /// open races the element's first mount, so the first frame that
    /// carries the card takes the keyboard.
    painted_once: bool,
    /// The armed stop (the dialog slot's rule): 0 the header's close,
    /// 1 the support link; Tab and Shift-Tab cycle, Enter and Space
    /// press.
    focused: Option<usize>,
}

impl AboutView {
    pub(crate) fn new(on_close: CloseReport, cx: &mut Context<Self>) -> Self {
        Self {
            heading: if cfg!(feature = "dev-identity") {
                "About DropTerm (Dev)"
            } else {
                "About DropTerm"
            },
            version: env!("CARGO_PKG_VERSION"),
            description: env!("CARGO_PKG_DESCRIPTION"),
            support_url: "https://github.com/l1br3-io/dropterm/issues",
            config_path: dropterm::core::config::store::store_dir()
                .join(dropterm::core::config::store::SETTINGS_FILE),
            license: env!("CARGO_PKG_LICENSE"),
            on_close,
            focus: cx.focus_handle(),
            painted_once: false,
            focused: None,
        }
    }

    /// The header's close and Escape's dismissal, the one sink (R2):
    /// the view asks; the shell owns the state.
    fn report_close(&self, window: &mut Window, cx: &mut App) {
        (Rc::clone(&self.on_close))(window, cx);
    }

    /// The armed stop's press (the dialog slot's rule): stop 0 the
    /// close, stop 1 the support link — whose keyboard press opens
    /// the browser exactly as its click does, and is never pressed by
    /// a headless test (the standing rule).
    fn press_armed_stop(&mut self, window: &mut Window, cx: &mut App) {
        match self.focused {
            Some(0) => self.report_close(window, cx),
            Some(1) => self.open_support_link(),
            _ => {}
        }
    }

    /// The support link's one act (about-popup R4, unchanged): the
    /// images panel's Open precedent — the system viewer detached,
    /// never the render loop waiting on a browser.
    fn open_support_link(&self) {
        if let Err(err) = open::that_detached(self.support_url) {
            eprintln!("dropterm: opening the support link failed: {err}");
        }
    }

    /// The card's body (about-popup R4, the content unchanged): the
    /// version, the description, the support link, the config path,
    /// and the license. The muted rows and the link keep their own
    /// adaptive colors; the card carries the theme's foreground for
    /// the rest (the old window's root rule, the black-on-dark report).
    fn body(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let url = self.support_url;
        v_flex()
            .p_4()
            .gap_2()
            .child(
                gpui::div()
                    .debug_selector(|| "about-version".to_string())
                    .child(format!("Version {}", self.version)),
            )
            .child(
                gpui::div()
                    .debug_selector(|| "about-description".to_string())
                    .text_color(cx.theme().muted_foreground)
                    .child(self.description),
            )
            .child(
                gpui::div()
                    .id("about-support-link")
                    .debug_selector(|| "about-support-link".to_string())
                    .text_color(cx.theme().primary)
                    .underline()
                    .cursor_pointer()
                    .child(self.support_url)
                    .on_mouse_down(gpui::MouseButton::Left, move |_, _, _| {
                        if let Err(err) = open::that_detached(url) {
                            eprintln!("dropterm: opening the support link failed: {err}");
                        }
                    }),
            )
            .child(
                gpui::div()
                    .debug_selector(|| "about-config-path".to_string())
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("Config: {}", self.config_path.display())),
            )
            .child(
                gpui::div()
                    .debug_selector(|| "about-license".to_string())
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("License: {}", self.license)),
            )
    }

    /// The header (about-popup R2): the title at its left, the close
    /// at its right — the door the window never had.
    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let close = cx.listener({
            move |view: &mut Self,
                  _: &gpui::ClickEvent,
                  window: &mut Window,
                  cx: &mut Context<Self>| {
                view.report_close(window, cx);
            }
        });
        h_flex()
            .h_10()
            .flex_none()
            .justify_between()
            .px_4()
            .pt_2()
            .debug_selector(|| "about-header".to_string())
            .child(gpui::div().text_xl().child(self.heading))
            .child(
                gpui::div()
                    .debug_selector(|| "about-close".to_string())
                    .flex_none()
                    .child(
                        Button::new("about-close")
                            .icon(IconName::Close)
                            .small()
                            .on_click(close),
                    ),
            )
    }

    /// The card (about-popup R1): 440 px wide, its presses its own —
    /// the occlusion keeps them off the scrim's press behind it.
    fn card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        gpui::div()
            .id("about-card")
            .debug_selector(|| "about-card".to_string())
            .occlude()
            .w(px(440.))
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .flex()
            .flex_col()
            .child(self.header(cx))
            .child(self.body(cx))
    }
}

impl gpui::Render for AboutView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The keyboard's first-paint repair (the dialog slot's own
        // pattern): focus applied at open races the element's first
        // mount, and a lost race strands the card key-dead under an
        // invisible scrim. The first frame that carries the card
        // takes the keyboard on the card's handle.
        if !self.painted_once && !self.focus.is_focused(window) {
            self.focus.focus(window, cx);
        }
        self.painted_once = true;
        let cycle = cx.listener(
            |view: &mut Self,
             event: &gpui::KeyDownEvent,
             window: &mut Window,
             cx: &mut Context<Self>| {
                match event.keystroke.key.as_str() {
                    // The two stops cycle (R5, the dialog slot's rule);
                    // 0 the close, 1 the support link — the header's
                    // close first, the DOM order the cycle follows.
                    "tab" => {
                        cx.stop_propagation();
                        view.focused = Some(crate::dialog_slot::next_stop(
                            view.focused,
                            ABOUT_STOPS,
                            event.keystroke.modifiers.shift,
                        ));
                        cx.notify();
                    }
                    "enter" | "space" => {
                        view.press_armed_stop(window, cx);
                    }
                    _ => {}
                }
            },
        );
        // The scrim root (the close-confirm's shape): the dimmed
        // terminal behind the centered card, the card's keyboard
        // anchored here. The overlay's root is out-of-flow — the
        // palette's own rule: an in-flow full-size sibling lays out
        // past the visible area (the invisible open). Absolute
        // against the shell's positioned overlay host puts the layer
        // on top.
        div()
            .debug_selector(|| "about-root".to_string())
            .absolute()
            .inset_0()
            .bg(gpui::rgba(0x0000_0080))
            .flex()
            .items_center()
            .justify_center()
            .key_context("about")
            .track_focus(&self.focus)
            .on_action({
                let on_close = Rc::clone(&self.on_close);
                move |_: &AboutDismiss, window, cx| {
                    // Escape's dismissal (R2): the view asks, one sink.
                    (on_close)(window, cx);
                }
            })
            .on_action(|_: &KeepKeyboard, _, cx| {
                // The Tab claim's pass-through (the dialog slot's
                // own): the cycle rides the key listener below.
                cx.propagate();
            })
            // The scrim's press (about-popup R2, assumption 2): the
            // dimmed terminal's click closes — the card's occlusion
            // keeps its own presses off this listener.
            .on_mouse_down(gpui::MouseButton::Left, {
                let on_close = Rc::clone(&self.on_close);
                move |_, window, cx| (on_close)(window, cx)
            })
            .on_key_down(cycle)
            .child(self.card(cx))
    }
}

/// The card's two stops (about-popup spec, R5): the header's close
/// and the support link.
const ABOUT_STOPS: usize = 2;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn the_menu_builds_the_toggle_help_quit_shape() {
        // The intended menu (the spec's objective): toggle first, about
        // between, quit last — the display order the About window's
        // arrival (T4) completes; T3 shipped the same model minus the
        // window (no dead menu item).
        let menu = TrayMenu::new(
            "DropTerm",
            "io.github.l1br3_io.dropterm",
            &[TrayAction::Toggle, TrayAction::About, TrayAction::Quit],
        );
        assert_eq!(menu.title, "DropTerm");
        assert_eq!(menu.icon, "io.github.l1br3_io.dropterm");
        assert_eq!(
            menu.items,
            vec![TrayAction::Toggle, TrayAction::About, TrayAction::Quit]
        );
    }

    #[test]
    fn activations_reach_the_sink_in_order_through_the_trait() {
        // The trait is the only path: the menu is presented through
        // `present`, the host's activations land in the sink in fire
        // order, and the menu the backend saw is the menu that was
        // presented — no side channel.
        let (tx, rx) = mpsc::channel();
        let tray = RecordingTray::with_host();
        let menu = TrayMenu::new("DropTerm", "icon", &[TrayAction::Toggle]);
        assert_eq!(tray.present(menu.clone(), tx), TrayPresence::Registered);
        assert_eq!(tray.menu(), Some(menu));
        for action in [TrayAction::Toggle, TrayAction::About, TrayAction::Quit] {
            tray.fire(action);
        }
        let drained: Vec<TrayAction> = [rx.try_recv(), rx.try_recv(), rx.try_recv()]
            .into_iter()
            .map(|received| received.expect("three activations queued"))
            .collect();
        assert_eq!(
            drained,
            vec![TrayAction::Toggle, TrayAction::About, TrayAction::Quit]
        );
    }

    /// The card's host window (the wizard rig's `WizardHost` shape):
    /// the view fills the window whole, and the key claims are the
    /// rig's own registration — the boot's call is the shell's.
    struct AboutHost {
        about: gpui::Entity<AboutView>,
    }

    impl gpui::Render for AboutHost {
        fn render(
            &mut self,
            _window: &mut Window,
            _cx: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            v_flex().size_full().child(self.about.clone())
        }
    }

    /// Opens the card in a host window, over a count of its close
    /// reports: the stub every pin reads instead of a shell.
    fn opened(
        cx: &mut gpui::TestAppContext,
    ) -> (
        gpui::Entity<AboutView>,
        std::rc::Rc<std::cell::Cell<usize>>,
        &mut gpui::VisualTestContext,
    ) {
        cx.update(gpui_component::init);
        let closes = std::rc::Rc::new(std::cell::Cell::new(0usize));
        let sink = std::rc::Rc::clone(&closes);
        let slot: std::rc::Rc<std::cell::RefCell<Option<gpui::Entity<AboutView>>>> =
            std::rc::Rc::new(std::cell::RefCell::new(None));
        let fill = std::rc::Rc::clone(&slot);
        let (_, ctx) = cx.add_window_view(move |_window, cx| {
            bind_about_keys(cx);
            let about = cx.new(|cx| {
                AboutView::new(
                    Rc::new(move |_window: &mut Window, _app: &mut App| {
                        sink.set(sink.get() + 1);
                    }),
                    cx,
                )
            });
            *fill.borrow_mut() = Some(about.clone());
            AboutHost { about }
        });
        let about = slot.borrow().clone().expect("the rig built the card");
        (about, closes, ctx)
    }

    #[gpui::test]
    fn the_about_card_carries_the_apps_identity(cx: &mut gpui::TestAppContext) {
        // T4's component test (about-popup R4): the card carries
        // exactly the spec's rows — version, description, support
        // link, config path, license. The link's browser open stays
        // the owner walk's row.
        let (about, _closes, ctx) = opened(cx);
        ctx.update(|_window, cx| {
            let view = about.read(cx);
            assert_eq!(view.version, env!("CARGO_PKG_VERSION"));
            assert_eq!(view.description, env!("CARGO_PKG_DESCRIPTION"));
            assert_eq!(
                view.support_url,
                "https://github.com/l1br3-io/dropterm/issues"
            );
            assert_eq!(
                view.config_path,
                dropterm::core::config::store::store_dir()
                    .join(dropterm::core::config::store::SETTINGS_FILE)
            );
            assert_eq!(view.license, "GPL-3.0-only");
        });
    }

    #[gpui::test]
    fn the_card_is_centered_and_440_wide(cx: &mut gpui::TestAppContext) {
        // The card's shape (about-popup R1, assumption 3): 440 px
        // wide, its height its content's, centered in the window.
        let (_about, _closes, ctx) = opened(cx);
        let window_size = ctx.update(|window, _| window.bounds().size);
        let card = ctx.debug_bounds("about-card").expect("the card renders");
        assert_eq!(card.size.width, gpui::px(440.), "the card is 440 px wide");
        assert_eq!(
            (card.center().x - window_size.width / 2.).abs(),
            gpui::px(0.),
            "the card is centered horizontally"
        );
        assert_eq!(
            (card.center().y - window_size.height / 2.).abs(),
            gpui::px(0.),
            "the card is centered vertically"
        );
    }

    #[gpui::test]
    fn the_card_shows_the_version_the_link_the_config_path_and_the_license(
        cx: &mut gpui::TestAppContext,
    ) {
        // The card's content renders inside its bounds (R4): every
        // field the identity pin reads lays out where a reader sees
        // it — the version, the description, the support link, the
        // config path, and the license.
        let (_about, _closes, ctx) = opened(cx);
        let card = ctx.debug_bounds("about-card").expect("the card renders");
        for row in [
            "about-version",
            "about-description",
            "about-support-link",
            "about-config-path",
            "about-license",
        ] {
            let bounds = ctx
                .debug_bounds(row)
                .unwrap_or_else(|| panic!("{row} renders"));
            assert!(
                card.contains(&bounds.center()),
                "{row} lays inside the card"
            );
        }
    }

    #[gpui::test]
    fn the_first_paint_takes_the_keyboard(cx: &mut gpui::TestAppContext) {
        // R5, keyboard rule 1: the card's own handle holds the
        // keyboard from its first frame.
        let (about, _closes, ctx) = opened(cx);
        ctx.update(|window, cx| {
            assert!(
                about.read(cx).focus.is_focused(window),
                "the card takes the keyboard on its first paint"
            );
        });
    }

    #[gpui::test]
    fn tab_cycles_the_two_stops_and_enter_on_the_close_stop_reports_close(
        cx: &mut gpui::TestAppContext,
    ) {
        // R5, the dialog slot's rule over two stops: 0 the header's
        // close, 1 the support link. Enter on the close stop reports
        // close; the link stop is never pressed (the standing rule —
        // its press opens a browser).
        let (about, closes, ctx) = opened(cx);
        ctx.simulate_keystrokes("tab");
        ctx.update(|_, cx| {
            assert_eq!(
                about.read(cx).focused,
                Some(0),
                "the first Tab arms the close stop"
            );
        });
        ctx.simulate_keystrokes("tab");
        ctx.update(|_, cx| {
            assert_eq!(
                about.read(cx).focused,
                Some(1),
                "the second Tab arms the support link"
            );
        });
        ctx.simulate_keystrokes("shift-tab");
        ctx.update(|_, cx| {
            assert_eq!(
                about.read(cx).focused,
                Some(0),
                "Shift-Tab steps back to the close stop"
            );
        });
        ctx.simulate_keystrokes("enter");
        ctx.run_until_parked();
        assert_eq!(closes.get(), 1, "Enter on the close stop reports close");
    }

    #[gpui::test]
    fn the_scrims_press_reports_close(cx: &mut gpui::TestAppContext) {
        // R2: a press on the dimmed terminal closes the card — the
        // rule of every scrim in the shell.
        let (_about, closes, ctx) = opened(cx);
        let card = ctx.debug_bounds("about-card").expect("the card renders");
        let at = gpui::point(card.origin.x - gpui::px(60.), card.origin.y);
        ctx.simulate_click(at, gpui::Modifiers::default());
        ctx.run_until_parked();
        assert_eq!(closes.get(), 1, "a scrim press reports close");
    }

    #[gpui::test]
    fn the_cards_press_stays(cx: &mut gpui::TestAppContext) {
        // The card's occlusion keeps its presses off the scrim (the
        // close-confirm's own rule): a press on the card closes
        // nothing.
        let (_about, closes, ctx) = opened(cx);
        let card = ctx.debug_bounds("about-card").expect("the card renders");
        let at = gpui::point(card.origin.x + gpui::px(30.), card.origin.y + gpui::px(80.));
        ctx.simulate_click(at, gpui::Modifiers::default());
        ctx.run_until_parked();
        assert_eq!(closes.get(), 0, "a card press stays");
    }

    #[test]
    fn the_no_host_degrade_arrives_as_data_never_a_panic() {
        // A desktop without a `StatusNotifierWatcher`: presenting
        // reports NoHost on the same return path — the call completes
        // (no panic by construction) and everything else about the
        // app is unchanged, the degrade riding as data.
        let (tx, _rx) = mpsc::channel();
        let tray = RecordingTray::without_host();
        assert_eq!(
            tray.present(TrayMenu::new("DropTerm", "icon", &[TrayAction::Quit]), tx),
            TrayPresence::NoHost
        );
    }
}

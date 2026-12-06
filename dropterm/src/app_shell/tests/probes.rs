use super::*;

pub(super) struct ConfirmVerbProbe {
    pub(super) fired: std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
}

impl gpui::Render for ConfirmVerbProbe {
    fn render(
        &mut self,
        _window: &mut Window,
        _cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        let cancel: ModalFn = {
            let fired = std::rc::Rc::clone(&self.fired);
            std::rc::Rc::new(move |_, _| fired.borrow_mut().push("cancel"))
        };
        let proceed: ModalFn = {
            let fired = std::rc::Rc::clone(&self.fired);
            std::rc::Rc::new(move |_, _| fired.borrow_mut().push("proceed"))
        };
        // The verbs at known seats — the window's own top-left
        // corners, inside sized frames — so the click needs no
        // card-layout geometry.
        gpui::div()
            .size_full()
            .child(gpui::div().absolute().top_0().left_0().child(confirm_verb(
                "probe-cancel",
                "Cancel",
                false,
                cancel,
            )))
            .child(
                gpui::div()
                    .absolute()
                    .top_0()
                    .left(px(200.))
                    .child(confirm_verb("probe-proceed", "Close Tab", true, proceed)),
            )
    }
}

pub(super) struct CloseConfirmProbe {
    fired: std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
    focus: gpui::FocusHandle,
    /// The armed verb — the shell's own slot in miniature, and
    /// the cycle/press closures below in miniature: the pair is
    /// written to mirror `close_confirm_modal`'s, so a drift on
    /// either side fails these walks. The `Rc` lets the closures
    /// reach the slot the way the shell's actions reach its own.
    armed: std::rc::Rc<std::cell::Cell<Option<usize>>>,
}

impl gpui::Render for CloseConfirmProbe {
    fn render(
        &mut self,
        _window: &mut Window,
        _cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        let cancel: ModalFn = {
            let fired = std::rc::Rc::clone(&self.fired);
            std::rc::Rc::new(move |_, _| fired.borrow_mut().push("cancel"))
        };
        let proceed: ModalFn = {
            let fired = std::rc::Rc::clone(&self.fired);
            std::rc::Rc::new(move |_, _| fired.borrow_mut().push("proceed"))
        };
        // The probe's own cycle/press, the shell's actions
        // mirrored: Tab cycles the armed slot, Enter presses it.
        // The verbs ride in cloned, the originals stay for the
        // layer's click wiring.
        let armed = std::rc::Rc::clone(&self.armed);
        let cycle = |first: usize, step: usize| -> ModalFn {
            let armed = std::rc::Rc::clone(&armed);
            let fired = std::rc::Rc::clone(&self.fired);
            std::rc::Rc::new(move |_, _| {
                let index = match armed.get() {
                    None => first,
                    Some(index) => (index + step) % CLOSE_CONFIRM_VERBS,
                };
                armed.set(Some(index));
                fired
                    .borrow_mut()
                    .push(if index == 0 { "cycle 0" } else { "cycle 1" });
            })
        };
        let next = cycle(0, 1);
        let prev = cycle(CLOSE_CONFIRM_VERBS - 1, CLOSE_CONFIRM_VERBS - 1);
        let press: ModalFn = {
            let armed = std::rc::Rc::clone(&self.armed);
            let listener_cancel = std::rc::Rc::clone(&cancel);
            let listener_proceed = std::rc::Rc::clone(&proceed);
            std::rc::Rc::new(move |window: &mut Window, cx: &mut App| match armed.get() {
                None => {}
                Some(0) => listener_cancel(window, cx),
                Some(_) => listener_proceed(window, cx),
            })
        };
        let colors = tab_bar::strip_pair(None);
        close_confirm_layer(
            "probe",
            colors,
            &self.focus,
            gpui::div().into_any_element(),
            &cancel,
            &proceed,
            &next,
            &prev,
            &press,
            self.armed.get(),
        )
    }
}

/// The close-confirm probe's mount: the modal layer over the
/// shell's own band shape, drawn once, its keyboard focused —
/// the palette's own harness shape, hosted by the Kit Root. The
/// hosting is the point: the app's windows are KitRoot-hosted
/// (`open_shaped_window`), and the Kit Root's surface div carries
/// the `Root` key context whose tab bindings sit above every
/// other surface's. A probe mounted bare hides that context from
/// the dispatch path, so its pins pass while the real window
/// routes Tab to the Root's traversal — the exact harness drift
/// that landed the sink green on 2026-11-26 while the hardware
/// stayed dead.
pub(super) fn mount_close_confirm_probe(
    cx: &mut gpui::TestAppContext,
) -> (
    gpui::VisualTestContext,
    gpui::Entity<CloseConfirmProbe>,
    std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
) {
    cx.update(gpui_component::init);
    // The boot's close-confirm binds: the verbs' keys in the
    // modal's own context, so they outrank the Kit Root's
    // `Root`-context tab traversal this mount deliberately hosts.
    cx.update(|cx| {
        cx.bind_keys([
            gpui::KeyBinding::new("tab", CloseConfirmNextVerb, Some("close-confirm")),
            gpui::KeyBinding::new("shift-tab", CloseConfirmPrevVerb, Some("close-confirm")),
            gpui::KeyBinding::new("enter", CloseConfirmPressVerb, Some("close-confirm")),
            gpui::KeyBinding::new("space", CloseConfirmPressVerb, Some("close-confirm")),
        ]);
    });
    let fired = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let probe = std::rc::Rc::clone(&fired);
    let handle = cx.update(|cx| {
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(px(640.), px(400.)),
                })),
                ..Default::default()
            },
            |window, cx| {
                let probe = cx.new(|cx| CloseConfirmProbe {
                    fired: probe,
                    focus: cx.focus_handle(),
                    armed: std::rc::Rc::new(std::cell::Cell::new(None)),
                });
                cx.new(|cx| KitRoot::new(probe, window, cx))
            },
        )
        .expect("open the modal probe window")
    });
    let root: gpui::Entity<KitRoot> = cx.update(|cx| {
        handle
            .root(cx)
            .expect("the probe window rides its Kit Root")
    });
    let entity: gpui::Entity<CloseConfirmProbe> = cx.update(|cx| {
        root.read(cx)
            .view()
            .clone()
            .downcast::<CloseConfirmProbe>()
            .expect("the probe is the Root's own content")
    });
    let mut cx = gpui::VisualTestContext::from_window(handle.into(), cx);
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    // The layer's keyboard hold: focused, the modal's standing
    // shape once the shell's arm has taken the seat.
    cx.update(|window, cx| {
        let focus = entity.read(cx).focus.clone();
        focus.focus(window, cx);
    });
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
    (cx, entity, fired)
}

/// The shell's standing bands painted as a root, in a column of
/// an optional fixed width: the headless render proof for a band,
/// since the real column needs a live pane.
pub(super) struct BandProbe {
    shell: Entity<Shell>,
    column: Option<f32>,
}

impl gpui::Render for BandProbe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bands = self
            .shell
            .update(cx, |shell, cx| shell.standing_bands(None, cx));
        let column = div()
            .size_full()
            .debug_selector(|| "probe-column".to_owned())
            .children(bands.into_iter().map(|(_, band)| band));
        let column: gpui::AnyElement = match self.column {
            Some(width) => div().w(px(width)).child(column).into_any_element(),
            None => column.into_any_element(),
        };
        div()
            .size_full()
            .debug_selector(|| "probe-root".to_owned())
            .child(column)
    }
}

/// A window root that composes the column around marker rows on
/// every render: elements are laid once, so a host that kept them
/// would paint a frame of nothing after the first.
pub(super) struct ColumnHost {
    pub(super) rows: crate::panels::ColumnRows,
}

impl gpui::Render for ColumnHost {
    fn render(
        &mut self,
        _window: &mut Window,
        _cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        // The elements stand in no row's order: a composer that
        // took the i-th element for the i-th row would lay the
        // wrong bands.
        let marker = |name: &'static str| {
            div()
                .h(px(10.))
                .flex_none()
                .debug_selector(move || name.to_owned())
                .into_any_element()
        };
        let bands = Vec::from([
            ("build".to_owned(), marker("row-build")),
            ("tab-strip".to_owned(), marker("row-strip")),
            ("chips".to_owned(), marker("row-chips")),
            ("logs".to_owned(), marker("row-logs")),
        ]);
        let pane = div()
            .h(px(100.))
            .debug_selector(|| "pane".to_owned())
            .into_any_element();
        div()
            .size_full()
            .flex()
            .flex_col()
            .children(Shell::column_children(&self.rows, pane, bands))
    }
}

/// A painted selector's bounds.
pub(super) fn bounds_of(
    visual: &mut gpui::VisualTestContext,
    selector: &'static str,
) -> gpui::Bounds<gpui::Pixels> {
    visual
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} painted"))
}

/// Click a painted element's center.
pub(super) fn click_selector(visual: &mut gpui::VisualTestContext, selector: &'static str) {
    let bounds = visual
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} painted"));
    visual.simulate_click(bounds.center(), gpui::Modifiers::default());
    visual.run_until_parked();
}

/// Click the field's frame: the pointer gives it the keyboard by
/// the toolkit's own rule.
pub(super) fn click_the_field(visual: &mut gpui::VisualTestContext) {
    let frame = visual
        .debug_bounds("panel-input-search-q")
        .expect("the field painted");
    visual.simulate_click(
        gpui::point(
            frame.origin.x + frame.size.width / 2.,
            frame.origin.y + frame.size.height / 2.,
        ),
        gpui::Modifiers::default(),
    );
    visual.run_until_parked();
}

/// Close a probe window over a shell's bands, so the next one
/// over the same shell is the only one: two at once fight over a
/// recorder cell and repaint without end.
pub(super) fn close_probe(mut visual: gpui::VisualTestContext) {
    visual.update(|window, _cx| window.remove_window());
}

/// The column's height as the shell last saw it: the resize
/// clamp's cap is half of it.
pub(super) fn column_height(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, height: f32) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.last_bounds = Some(gpui::Bounds {
                origin: gpui::Point::default(),
                size: gpui::size(px(800.), px(height)),
            });
        });
    });
}

/// The press, the moves, and the release of a header drag on
/// `selector`'s window: the press `press_in` from its origin, each
/// move a step of `travel`, the release at the last. The frames
/// between are painted.
pub(super) fn drag_window(
    visual: &mut gpui::VisualTestContext,
    selector: &'static str,
    press_in: gpui::Point<gpui::Pixels>,
    travel: &[(f32, f32)],
) {
    let (x, y, _, _) = xywh(visual, selector);
    let press = gpui::point(x + press_in.x, y + press_in.y);
    left_down(visual, press);
    let mut at = press;
    for (dx, dy) in travel {
        at = gpui::point(at.x + px(*dx), at.y + px(*dy));
        left_move(visual, at);
    }
    left_up(visual, at);
}

/// Open a band probe over the shell and paint two frames: the
/// first records each band's laid width, the second fits against it.
pub(super) fn draw_band_probe(
    shell: &Entity<Shell>,
    column: Option<f32>,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    let probe = cx.update(|cx| {
        cx.new(|_| BandProbe {
            shell: shell.clone(),
            column,
        })
    });
    let window = cx.update(|cx| {
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(px(800.), px(80.)),
                })),
                ..Default::default()
            },
            |_window, _cx| probe.clone(),
        )
        .expect("the window opens")
    });
    let mut visual = gpui::VisualTestContext::from_window(window.into(), cx);
    draw_a_frame(&mut visual);
    draw_a_frame(&mut visual);
    visual
}

/// Open a probe window over the shell under the Kit Root, the
/// production wrap, and paint one frame. The Root's own Tab
/// traversal is live here, so a Tab claim is proven against it;
/// the harness binds the field's keys as the boot does.
pub(super) fn draw_rail_probe_rooted(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    draw_probe_rooted(shell, cx, false)
}

/// The fixtures' one field.
pub(super) fn field_key() -> FieldKey {
    FieldKey {
        view: "search".to_owned(),
        field: "q".to_owned(),
    }
}

/// The field's text as its input holds it; `None` when no input
/// stands.
pub(super) fn field_text(shell: &Shell, cx: &gpui::App, key: &FieldKey) -> Option<String> {
    shell
        .panel_inputs
        .get(key)
        .map(|input| input.state.read(cx).value().to_string())
}

/// The shell's gate on, and its rail and floating Panels painted
/// once under the Kit Root (panel-float): the keyboard pins'
/// harness.
pub(super) fn float_on_rooted(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    draw_probe_rooted(shell, cx, true)
}

/// Who holds the keyboard: `"q"`, `"go"`, or `"none"` when no
/// field does. Any other holder, a field twice, or the two at once
/// is named too, so a pin never mistakes a stranger for a field.
pub(super) fn holder(visual: &mut gpui::VisualTestContext, shell: &Entity<Shell>) -> &'static str {
    visual.update(|window, cx| {
        let holds = |key: &FieldKey| {
            shell
                .read(cx)
                .panel_inputs
                .get(key)
                .is_some_and(|input| input.state.read(cx).focus_handle(cx).is_focused(window))
        };
        let (q, go) = (holds(&field_key()), holds(&go_key()));
        match (q, go, window.focused(cx).is_some()) {
            (true, false, _) => "q",
            (false, true, _) => "go",
            (true, true, _) => "both fields",
            (false, false, true) => "another handle",
            (false, false, false) => "none",
        }
    })
}

/// Whether `handle` holds the keyboard in the popup's window.
pub(super) fn holds_the_keyboard(
    settings: &mut gpui::VisualTestContext,
    handle: &gpui::FocusHandle,
) -> bool {
    settings.update(|window, _| handle.is_focused(window))
}

/// Whether `inner` lies whole inside `outer`.
pub(super) fn inside(inner: gpui::Bounds<gpui::Pixels>, outer: gpui::Bounds<gpui::Pixels>) -> bool {
    inner.origin.x >= outer.origin.x
        && inner.origin.y >= outer.origin.y
        && inner.origin.x + inner.size.width <= outer.origin.x + outer.size.width
        && inner.origin.y + inner.size.height <= outer.origin.y + outer.size.height
}

/// The pointer's press on a left button, and a frame.
pub(super) fn left_down(visual: &mut gpui::VisualTestContext, at: gpui::Point<gpui::Pixels>) {
    visual.simulate_mouse_down(at, gpui::MouseButton::Left, gpui::Modifiers::default());
    draw_a_frame(visual);
}

/// The pressed pointer's move to `to`, and a frame.
pub(super) fn left_move(visual: &mut gpui::VisualTestContext, to: gpui::Point<gpui::Pixels>) {
    visual.simulate_mouse_move(
        to,
        Some(gpui::MouseButton::Left),
        gpui::Modifiers::default(),
    );
    draw_a_frame(visual);
}

/// The pointer's release at `at`, and a frame.
pub(super) fn left_up(visual: &mut gpui::VisualTestContext, at: gpui::Point<gpui::Pixels>) {
    visual.simulate_mouse_up(at, gpui::MouseButton::Left, gpui::Modifiers::default());
    draw_a_frame(visual);
}

/// Paint frames until the pane's rows carry `text`, a few seconds
/// at most; a timeout names the rows, so a keystroke that never
/// landed cannot pass for one that did.
pub(super) fn pane_shows(
    settings: &mut gpui::VisualTestContext,
    terminal: &Mutex<dropterm::core::terminal::Terminal>,
    text: &str,
) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        paint_settings(settings);
        if terminal
            .lock()
            .expect("engine lock")
            .visible_rows()
            .iter()
            .any(|row| row.contains(text))
        {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// The shell's rail, gated on and painted once.
pub(super) fn rail_on(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    draw_rail_probe(shell, cx)
}

/// A window's painted bounds as `(x, y, w, h)`.
pub(super) fn xywh(
    visual: &mut gpui::VisualTestContext,
    selector: &'static str,
) -> (gpui::Pixels, gpui::Pixels, gpui::Pixels, gpui::Pixels) {
    let bounds = visual
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} painted"));
    (
        bounds.origin.x,
        bounds.origin.y,
        bounds.size.width,
        bounds.size.height,
    )
}

pub(super) fn draw_probe_rooted(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
    floating: bool,
) -> gpui::VisualTestContext {
    let probe = cx.update(|cx| {
        bind_panel_input_keys(cx);
        cx.new(|_| RailProbe {
            shell: shell.clone(),
            floating,
        })
    });
    let window = cx.update(|cx| {
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(px(1000.), px(800.)),
                })),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| gpui_component::Root::new(probe.clone(), window, cx)),
        )
        .expect("the window opens")
    });
    let mut visual = gpui::VisualTestContext::from_window(window.into(), cx);
    draw_a_frame(&mut visual);
    visual
}

/// The fixtures' second field.
pub(super) fn go_key() -> FieldKey {
    FieldKey {
        view: "search".to_owned(),
        field: "go".to_owned(),
    }
}

/// A window root that paints one Shell's rail column around an
/// empty column — the rail's headless render proof, since a real
/// Shell render needs a live pane and every pane carries a PTY
/// reader thread. The root and the column carry the selectors the
/// pins read the column's bounds from.
pub(super) struct RailProbe {
    shell: Entity<Shell>,
    /// Whether the floating Panels paint over the rail, the way
    /// `Shell::render` composes them (panel-float).
    floating: bool,
}

/// Paint the probe window once, so the selectors' bounds are the
/// frame's.
pub(super) fn draw_a_frame(visual: &mut gpui::VisualTestContext) {
    visual.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
}

/// The rail's probe with the floating Panels over it (panel-float).
pub(super) fn draw_float_probe(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    draw_probe(shell, cx, true)
}

/// Open a probe window over the shell and paint one frame.
pub(super) fn draw_rail_probe(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    draw_probe(shell, cx, false)
}

pub(super) fn draw_probe(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
    floating: bool,
) -> gpui::VisualTestContext {
    let probe = cx.update(|cx| {
        cx.new(|_| RailProbe {
            shell: shell.clone(),
            floating,
        })
    });
    let window = cx.update(|cx| {
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds {
                    origin: gpui::Point::default(),
                    size: gpui::size(px(1000.), px(800.)),
                })),
                ..Default::default()
            },
            |_window, _cx| probe.clone(),
        )
        .expect("the window opens")
    });
    let mut visual = gpui::VisualTestContext::from_window(window.into(), cx);
    draw_a_frame(&mut visual);
    visual
}

impl gpui::Render for RailProbe {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let column = div()
            .size_full()
            .debug_selector(|| "probe-column".to_string());
        let bounds = window.bounds();
        let with_floating = self.floating;
        let rail_column = self.shell.update(cx, |shell, cx| {
            // The shell's own head step (panel-controls): the
            // fields follow the content before the rail paints.
            shell.mount_panel_fields(window, cx);
            let column = shell.rail_column(column, cx);
            if !with_floating {
                return column;
            }
            // `Shell::render` stamps the surface before its tail
            // composes; the probe stamps it the same way.
            shell.last_bounds = Some(bounds);
            shell.floating_overlay(column, cx)
        });
        div()
            .size_full()
            .debug_selector(|| "probe-root".to_string())
            .child(rail_column)
    }
}

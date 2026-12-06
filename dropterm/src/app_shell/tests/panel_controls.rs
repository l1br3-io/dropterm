use super::*;
// --- the rail's fields (panel-controls, CTL1) ---

/// A view's answer holding two fields between two text rows: the
/// rail's field fixtures, the walk fixture's shape.
const FIELD_VIEW: &str = "return { rows = {\n\
         { field = 'q', placeholder = 'Filter…' },\n\
         { text = 'alpha' },\n\
         { field = 'go', placeholder = 'Jump to a number' },\n\
         { text = 'bravo' },\n\
       } }";

/// A Shell over one plugin whose `search` view answers `view`
/// (the body of its handler), drained until the answer lands in
/// the rail: the registry's report, the ask, the reply.
fn shell_with_a_view(cx: &mut gpui::TestAppContext, view: &str) -> Entity<Shell> {
    shell_with_a_seated_view(cx, "right-rail", view)
}

/// A field paints its own frame in the rail, in row order
/// (panel-controls): under its own selector, inside its section.
/// The lay gives a field no press id (the rail's own pin), so no
/// `panel-row-` target stands for it.
#[gpui::test]
fn a_field_paints_its_frame_inside_the_rail_in_row_order(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view(cx, FIELD_VIEW);
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    let mut visual = draw_rail_probe(&shell, cx);
    let section = visual
        .debug_bounds("panel-view-search")
        .expect("the view section painted");
    let first = visual
        .debug_bounds("panel-input-search-q")
        .expect("the first field painted");
    let second = visual
        .debug_bounds("panel-input-search-go")
        .expect("the second field painted");
    for frame in [first, second] {
        assert!(
            frame.size.width > px(0.),
            "a field takes the rail's width: {frame:?}"
        );
        assert!(
            frame.origin.x >= section.origin.x
                && frame.origin.x + frame.size.width <= section.origin.x + section.size.width,
            "a field paints inside its section: {frame:?} in {section:?}"
        );
    }
    assert!(
        second.origin.y >= first.origin.y + first.size.height,
        "the fields lay in row order: {second:?} after {first:?}"
    );
}

/// A Shell over the `toolkit` plugin, whose `search` view answers
/// a chip and a text row, and the `neighbor` plugin, which opens
/// a channel naming every `press` it hears and one more on each
/// `wake`; drained until the view's answer lands.
fn shell_with_a_chipped_view(cx: &mut gpui::TestAppContext) -> Entity<Shell> {
    let toolkit = format!(
        "d.panel_view('search', {{ container = 'right-rail', title = 'Search' }}, function()\n\
             return {{ rows = {{ {{ chip = 'clock', text = '◷ 12:30' }}, {{ text = 'after' }} }} }}\n\
             end)\n\
             d.output('{OUTPUT_SENTINEL}')"
    );
    let neighbor = "d.on('slot-event', function(p)\n\
             if p.kind == 'press' then d.output('saw-press-' .. p.element_id) end\n\
             end)\n\
             d.on('wake', function(p) d.output('woke-' .. tostring(p.n)) end)";
    let (shell, _plugins) =
        shell_over_output_plugins(&[("toolkit", &toolkit), ("neighbor", neighbor)], cx);
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the load ran: the sentinel channel stands"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell
            .panel_views
            .iter()
            .any(|view| view.id == "search")),
        "the registry's report lands"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| shell
            .panel_rail
            .sections_laid(&dropterm::core::style_engine::StyleSet::default())
            .iter()
            .any(|section| section.id == "search")),
        "the view's answer lands"
    );
    shell
}

/// A chip in a rail view paints as a text row and is no press
/// target (panel-bands): its text stands inside its section, a
/// click on it emits no `press`, the text row after it numbers as
/// the entry it is, and the render-head pass builds no input for
/// it.
#[gpui::test]
fn a_chip_in_the_rail_paints_as_text_and_is_no_press_target(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_chipped_view(cx);
    let mut visual = rail_on(&shell, cx);
    let section = visual
        .debug_bounds("panel-view-search")
        .expect("the view section painted");
    let chip = visual
        .debug_bounds("panel-chip-search-clock")
        .expect("the chip painted as text");
    assert!(
        chip.size.width > px(0.) && chip.size.height > px(0.),
        "the chip takes room: {chip:?}"
    );
    assert!(
        chip.origin.x >= section.origin.x
            && chip.origin.x + chip.size.width <= section.origin.x + section.size.width,
        "the chip paints inside its section: {chip:?} in {section:?}"
    );
    assert!(
        cx.update(|cx| shell.read(cx).panel_inputs.is_empty()),
        "the render-head pass builds no input for a chip"
    );

    visual.simulate_click(
        gpui::point(
            chip.origin.x + chip.size.width / 2.,
            chip.origin.y + chip.size.height / 2.,
        ),
        gpui::Modifiers::default(),
    );
    visual.run_until_parked();
    wake_the_host(&shell, cx, 1);
    assert!(
        drain_until(&mut visual, &shell, |shell| channel_stands(
            shell, "neighbor", "woke-1"
        )),
        "the wake behind the click is served"
    );
    let heard: Vec<String> = cx.update(|cx| {
        output_seats(shell.read(cx))
            .into_iter()
            .map(|(_, name)| name)
            .filter(|name| name.starts_with("saw-press"))
            .collect()
    });
    assert_eq!(
        heard,
        Vec::<String>::new(),
        "a click on a chip emits no press"
    );

    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_row_pressed("search", "1")));
    wake_the_host(&shell, cx, 2);
    assert!(
        drain_until(&mut visual, &shell, |shell| channel_stands(
            shell,
            "neighbor",
            "saw-press-1"
        )),
        "the text row after the chip is the press target 1: the chip took the first place"
    );
}

// --- the field's store (panel-controls, CTL2) ---

/// The last text row the `search` view paints: the ask counter,
/// or `bravo`.
fn last_text_row(shell: &Shell) -> Option<String> {
    let laid = shell
        .panel_rail
        .sections_laid(&dropterm::core::style_engine::StyleSet::default());
    let section = laid.iter().find(|section| section.id == "search")?;
    let text = laid_text_row(section.rows.last()?).runs[0].text.clone();
    Some(text)
}

/// Press Enter as the Wayland backend delivers it: the named
/// key with no `key_char`, since a control character never carries
/// one (gpui-pre-linux, `keystroke_from_xkb`). `simulate_keystrokes`
/// would parse one, and the window feeds a `key_char` to the
/// focused input once the key propagates: a newline the single-line
/// field normalizes away and still reports as a change.
fn press_enter(visual: &mut gpui::VisualTestContext) {
    let mut keystroke = gpui::Keystroke::parse("enter").expect("'enter' parses");
    keystroke.key_char = None;
    visual.simulate_event(gpui::KeyDownEvent {
        keystroke,
        is_held: false,
        prefer_character_input: false,
    });
    visual.run_until_parked();
}

/// Whether the field's input holds the keyboard.
fn field_holds(
    visual: &mut gpui::VisualTestContext,
    shell: &Entity<Shell>,
    key: &FieldKey,
) -> bool {
    visual.update(|window, cx| {
        shell
            .read(cx)
            .panel_inputs
            .get(key)
            .is_some_and(|input| input.state.read(cx).focus_handle(cx).is_focused(window))
    })
}

/// Apply a reply for the `search` view by hand: the call the
/// drain makes after a fresh ask.
fn apply_view_reply(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
    rows: Vec<dropterm::core::slots::PanelItem>,
) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.panel_rail.note_dirty();
            let token = shell
                .panel_rail
                .requery_due(Instant::now(), true, None)
                .expect("a dirty rail asks");
            shell.panel_rail.apply_reply(
                token,
                false,
                vec![dropterm::core::lua_host::PanelAnswerRow {
                    id: "search".to_owned(),
                    content: Some(dropterm::core::slots::PanelContent::Rows { rows }),
                }],
            );
        });
    });
}

/// A field row: `q`, hinted, with `value` and `set` together or
/// neither.
fn seeded_field(value: Option<&str>, set: Option<u64>) -> dropterm::core::slots::PanelItem {
    dropterm::core::slots::PanelItem::Field(dropterm::core::slots::PanelField {
        field: "q".to_owned(),
        placeholder: Some("Filter…".to_owned()),
        value: value.map(str::to_owned),
        set,
    })
}

/// The field takes the Kit's input, seeded and hinted, and typed
/// text stands across an applied reply carrying the same `value`
/// and `set` (panel-controls).
#[gpui::test]
fn typed_text_stands_across_an_applied_reply_carrying_the_same_value_and_set(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view(cx, ASKING_VIEW);
    let mut visual = rail_on(&shell, cx);
    let key = field_key();
    let frame = visual
        .debug_bounds("panel-input-search-q")
        .expect("the field painted");
    assert!(
        frame.size.height > px(0.),
        "the Kit input gives the frame its height: {frame:?}"
    );
    let (value, placeholder) = cx.update(|cx| {
        let state = &shell.read(cx).panel_inputs[&key].state;
        (
            state.read(cx).value().to_string(),
            state.read(cx).presentation().placeholder().to_string(),
        )
    });
    assert_eq!(value, "", "the input is seeded from the script's value");
    assert_eq!(placeholder, "Filter…", "and hinted");

    click_the_field(&mut visual);
    assert!(
        field_holds(&mut visual, &shell, &key),
        "the click gives the field the keyboard"
    );
    visual.simulate_input("bra");
    visual.run_until_parked();
    cx.update(|cx| {
        assert_eq!(
            field_text(shell.read(cx), cx, &key).as_deref(),
            Some("bra"),
            "the input holds the typed text"
        );
    });

    // An applied reply carrying the same `value` and `set`: the
    // ask counter row says it landed. The surface is shown first,
    // as a re-ask needs it (panel-bands ruling 20).
    show_the_surface(&shell, cx);
    for ask in 2..=3 {
        cx.update(|cx| {
            shell.update(cx, |shell, _| {
                shell.panel_rail.note_dirty();
                shell.panel_ask_tick();
            });
        });
        assert!(
            drain_until(&mut visual, &shell, |shell| last_text_row(shell).as_deref()
                == Some(format!("ask {ask}").as_str())),
            "reply {ask} landed; the last row reads {:?}",
            cx.update(|cx| last_text_row(shell.read(cx)))
        );
        draw_a_frame(&mut visual);
        assert_eq!(
            cx.update(|cx| field_text(shell.read(cx), cx, &key)),
            Some("bra".to_owned()),
            "the typed text stands across applied reply {ask}"
        );
    }
}

/// A reply with a changed `set` replaces the text and the ledger
/// takes the script's; the same `set` again leaves what was typed
/// since (panel-controls).
#[gpui::test]
fn a_reply_with_a_changed_set_replaces_the_text_and_the_same_set_again_leaves_it(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view(cx, FIELD_VIEW);
    let mut visual = rail_on(&shell, cx);
    let key = field_key();
    click_the_field(&mut visual);
    visual.simulate_input("bra");
    visual.run_until_parked();

    apply_view_reply(&shell, cx, vec![seeded_field(Some("cha"), Some(1))]);
    draw_a_frame(&mut visual);
    cx.update(|cx| {
        assert_eq!(
            field_text(shell.read(cx), cx, &key),
            Some("cha".to_owned()),
            "a changed set replaces the text"
        );
    });

    visual.simulate_input("r");
    visual.run_until_parked();
    apply_view_reply(&shell, cx, vec![seeded_field(Some("cha"), Some(1))]);
    draw_a_frame(&mut visual);
    cx.update(|cx| {
        assert_eq!(
            field_text(shell.read(cx), cx, &key),
            Some("char".to_owned()),
            "the same set again leaves what was typed since"
        );
    });
}

/// A dropped field leaves the store, and one that held the
/// keyboard no longer holds it (panel-controls). No code hands the
/// keyboard on here: the input's handle dies with the input, and
/// the toolkit blurs the window itself (gpui-pre 0.3.12,
/// `Window::focused` reads a dropped handle as no holder). The pin
/// holds the outcome, so a repair added here would have to earn it.
#[gpui::test]
fn a_dropped_field_leaves_the_store_and_no_longer_holds_the_keyboard(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view(cx, FIELD_VIEW);
    let mut visual = rail_on(&shell, cx);
    let key = field_key();
    click_the_field(&mut visual);
    assert!(
        field_holds(&mut visual, &shell, &key),
        "the field holds the keyboard before the drop"
    );

    // The script's answer no longer carries the field.
    apply_view_reply(
        &shell,
        cx,
        vec![dropterm::core::slots::PanelItem::Row(
            dropterm::core::slots::PanelRow {
                spans: vec![dropterm::core::slots::Span {
                    text: "alpha".to_owned(),
                    class: None,
                    id: None,
                    style: Vec::new(),
                }],
                id: None,
                class: None,
                style: Vec::new(),
            },
        )],
    );
    draw_a_frame(&mut visual);
    cx.update(|cx| {
        let shell = shell.read(cx);
        assert!(!shell.panel_inputs.contains_key(&key), "the input is gone");
    });
    // The ledger forgot the field too: answering with it again is
    // a first sight, seeded from the script, not the typed text.
    apply_view_reply(&shell, cx, vec![seeded_field(None, None)]);
    draw_a_frame(&mut visual);
    cx.update(|cx| {
        assert_eq!(
            field_text(shell.read(cx), cx, &key),
            Some(String::new()),
            "the field is back empty: its typed text died with the entry"
        );
    });
    assert!(
        visual.update(|window, cx| window.focused(cx).is_none()),
        "no handle holds the keyboard: the dropped field's blurred"
    );
}

/// The show's reset parks the inputs; the next frame builds the
/// window its own, from the text the ledger kept (panel-controls).
#[gpui::test]
fn a_parked_field_rebuilds_with_its_text(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view(cx, FIELD_VIEW);
    let mut visual = rail_on(&shell, cx);
    let key = field_key();
    click_the_field(&mut visual);
    visual.simulate_input("bra");
    visual.run_until_parked();
    let before = cx.update(|cx| {
        shell.read(cx).panel_inputs[&key]
            .state
            .read(cx)
            .value()
            .to_string()
    });
    assert_eq!(before, "bra");
    let before = cx.update(|cx| shell.read(cx).panel_inputs[&key].state.entity_id());

    cx.update(|cx| reset_show_watch(cx, &shell));
    cx.update(|cx| {
        assert!(
            shell.read(cx).panel_inputs.is_empty(),
            "the show's reset parks the inputs"
        );
    });
    draw_a_frame(&mut visual);
    cx.update(|cx| {
        let shell = shell.read(cx);
        let after = shell.panel_inputs[&key].state.entity_id();
        assert_ne!(
            before, after,
            "the next frame builds the window its own input"
        );
        assert_eq!(
            shell.panel_inputs[&key].state.read(cx).value().to_string(),
            "bra",
            "from the text the ledger kept"
        );
    });
}

// --- the field's events through the shell (panel-controls, CTL3) ---

/// The neighbor every field pin watches: a plugin with no view,
/// opening one channel per `slot-event` kind it hears.
const NEIGHBOR: &str = "d.on('slot-event', function(p)\n\
         if p.kind == 'press' then d.output('neighbor-saw-press')\n\
         elseif p.kind == 'input:change' or p.kind == 'input:submit' then d.output('neighbor-saw-input') end\n\
         end)";

/// A Shell over the `owner` plugin (the `search` view with its
/// field and a text row, the slot-event echo, a `ping` command
/// opening a channel, and the sentinel) and `others`, drained
/// until the view's answer lands.
fn shell_over_field_owner(cx: &mut gpui::TestAppContext, others: &[(&str, &str)]) -> Entity<Shell> {
    let owner = format!(
        "d.panel_view('search', {{ container = 'right-rail', title = 'Search' }}, function()\n\
             return {{ rows = {{ {{ field = 'q', placeholder = 'Filter…' }}, {{ text = 'alpha' }} }} }}\n\
             end)\n\
             d.command('ping', 'Ping', function() d.output('pinged') end)\n\
             {SLOT_ECHO}\n\
             d.output('{OUTPUT_SENTINEL}')"
    );
    let mut plugins: Vec<(&str, &str)> = others.to_vec();
    plugins.push(("owner", owner.as_str()));
    let (shell, _plugins) = shell_over_output_plugins(&plugins, cx);
    assert!(
        drain_until(cx, &shell, sentinel_stands),
        "the load ran: the sentinel channel stands"
    );
    assert!(
        drain_until(cx, &shell, |shell| shell
            .panel_views
            .iter()
            .any(|view| view.id == "search")),
        "the registry's report lands"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_ask_tick()));
    assert!(
        drain_until(cx, &shell, |shell| {
            shell
                .panel_rail
                .sections_laid(&dropterm::core::style_engine::StyleSet::default())
                .iter()
                .any(|section| section.id == "search")
        }),
        "the view's answer lands"
    );
    shell
}

/// Drain until an echo's title that is not among `seen` stands as
/// the shell's pending dialog, then take it, so the next echo is
/// told apart. `None` at the deadline.
fn next_echo(
    visual: &mut gpui::VisualTestContext,
    shell: &Entity<Shell>,
    seen: &[String],
) -> Option<String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let fresh = visual.update(|_window, cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                let title = shell.pending_dialog.as_ref().map(|spec| spec.title.clone());
                if title.as_ref().is_some_and(|title| !seen.contains(title)) {
                    shell.pending_dialog = None;
                    title
                } else {
                    None
                }
            })
        });
        if fresh.is_some() || Instant::now() >= deadline {
            return fresh;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Send the owner's `ping` command: a sentinel for the serial
/// host, served after everything sent before it.
fn ping(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::RunCommand {
                    name: "ping".to_owned(),
                    tab: 1,
                });
        });
    });
}

/// Typing and Enter over a real host reach the owner alone
/// (panel-controls): one `input:change` echo per keystroke with
/// exactly five keys, then one `input:submit`, and no echo beyond
/// those; the neighbor hears none of them and does hear a row
/// press of the same view.
#[gpui::test]
fn typing_and_enter_reach_the_owner_alone_and_a_row_press_stays_on_the_bus(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_over_field_owner(cx, &[("neighbor", NEIGHBOR)]);
    let mut visual = rail_on(&shell, cx);
    let key = field_key();
    click_the_field(&mut visual);
    assert!(
        field_holds(&mut visual, &shell, &key),
        "the click gives the field the keyboard"
    );

    let mut seen = Vec::new();
    for (input, expected) in [
        (
            "a",
            "element_id kind slot surface value | input:change | q | - | a",
        ),
        (
            "b",
            "element_id kind slot surface value | input:change | q | - | ab",
        ),
        (
            "enter",
            "element_id kind slot surface value | input:submit | q | - | ab",
        ),
    ] {
        if input == "enter" {
            press_enter(&mut visual);
        } else {
            visual.simulate_input(input);
            visual.run_until_parked();
        }
        let echo = next_echo(&mut visual, &shell, &seen)
            .unwrap_or_else(|| panic!("the echo of {input:?} lands"));
        assert_eq!(echo, expected, "after {input:?}");
        seen.push(echo);
    }
    assert!(
        field_holds(&mut visual, &shell, &key),
        "Enter moves no focus: the field keeps the keyboard"
    );

    // Exactly those three: the serial host serves a command sent
    // now after anything the typing queued, and then no echo
    // stands.
    ping(&shell, cx);
    assert!(
        drain_until(&mut visual, &shell, |shell| channel_stands(
            shell, "owner", "pinged"
        )),
        "the command behind the typing was served"
    );
    cx.update(|cx| {
        assert!(
            shell.read(cx).pending_dialog.is_none(),
            "no echo beyond the three"
        );
    });

    // The neighbor proof: a row press of the same view is bus-wide,
    // and once the neighbor's channel for it stands, anything it
    // would have opened for the field's events stands too.
    cx.update(|cx| shell.update(cx, |shell, _| shell.panel_row_pressed("search", "1")));
    assert!(
        drain_until(&mut visual, &shell, |shell| channel_stands(
            shell,
            "neighbor",
            "neighbor-saw-press"
        )),
        "the neighbor hears the row press"
    );
    cx.update(|cx| {
        assert!(
            !channel_stands(shell.read(cx), "neighbor", "neighbor-saw-input"),
            "the neighbor never heard the field: {:?}",
            output_seats(shell.read(cx))
        );
    });
}

/// A script's set replaces the text and emits no `input:change`
/// (panel-controls): once a command sent after the set is served,
/// no echo stands.
#[gpui::test]
fn a_scripts_set_replaces_the_text_and_emits_no_input_change(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_field_owner(cx, &[]);
    let mut visual = rail_on(&shell, cx);
    let key = field_key();
    click_the_field(&mut visual);
    visual.simulate_input("x");
    visual.run_until_parked();
    let first = next_echo(&mut visual, &shell, &[]).expect("the keystroke's echo lands");
    assert_eq!(
        first,
        "element_id kind slot surface value | input:change | q | - | x"
    );

    apply_view_reply(&shell, cx, vec![seeded_field(Some("cha"), Some(1))]);
    draw_a_frame(&mut visual);
    assert_eq!(
        cx.update(|cx| field_text(shell.read(cx), cx, &key)),
        Some("cha".to_owned()),
        "the set replaced the text"
    );

    ping(&shell, cx);
    assert!(
        drain_until(&mut visual, &shell, |shell| channel_stands(
            shell, "owner", "pinged"
        )),
        "the command behind the set was served"
    );
    cx.update(|cx| {
        assert!(
            shell.read(cx).pending_dialog.is_none(),
            "the set emitted no input:change: no echo stands"
        );
    });
}
// --- the field's keyboard (panel-controls, CTL4) ---

/// The shell's gate on, and its rail painted once under the Kit
/// Root.
fn rail_on_rooted(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) -> gpui::VisualTestContext {
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    draw_rail_probe_rooted(shell, cx)
}

/// A window root that paints one Shell's rail column beside a
/// column holding one focusable tab stop of its own: the Tab pins'
/// harness. With the two fields a window's only stops, the Kit
/// Root's own traversal cycles them and a claim cannot be told
/// from it; a stop outside the rail is what an unclaimed Tab
/// reaches.
struct FieldKeysProbe {
    shell: Entity<Shell>,
    outside: gpui::FocusHandle,
}

impl gpui::Render for FieldKeysProbe {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let outside = self.outside.clone();
        let column = div()
            .size_full()
            .debug_selector(|| "probe-column".to_string())
            .child(
                div()
                    .id("probe-outside")
                    .tab_stop(true)
                    .track_focus(&outside)
                    .debug_selector(|| "probe-outside".to_string())
                    .w_full()
                    .h(gpui::px(24.)),
            );
        self.shell.update(cx, |shell, cx| {
            shell.mount_panel_fields(window, cx);
            shell.rail_column(column, cx)
        })
    }
}

/// The shell's gate on, and its rail painted once beside an
/// outside tab stop, under the Kit Root.
fn field_keys_on_rooted(
    shell: &Entity<Shell>,
    cx: &mut gpui::TestAppContext,
) -> gpui::VisualTestContext {
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    let probe = cx.update(|cx| {
        bind_panel_input_keys(cx);
        cx.new(|cx| FieldKeysProbe {
            shell: shell.clone(),
            outside: cx.focus_handle().tab_stop(true),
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

/// Tab and Shift-Tab move among one view's fields and never out of
/// the rail (panel-controls): ten rounds either way under the Kit
/// Root with a tab stop standing outside it, the list wrapping at
/// its end, and no handle outside the two ever holding the
/// keyboard.
#[gpui::test]
fn tab_and_shift_tab_cycle_a_views_fields_and_never_leave_the_rail(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view(cx, FIELD_VIEW);
    let mut visual = field_keys_on_rooted(&shell, cx);
    click_the_field(&mut visual);
    assert_eq!(
        holder(&mut visual, &shell),
        "q",
        "the click gives the first field the keyboard"
    );
    for round in 1..=10 {
        visual.simulate_keystrokes("tab");
        visual.run_until_parked();
        assert_eq!(
            holder(&mut visual, &shell),
            "go",
            "round {round}: Tab moves to the view's next field"
        );
        visual.simulate_keystrokes("shift-tab");
        visual.run_until_parked();
        assert_eq!(
            holder(&mut visual, &shell),
            "q",
            "round {round}: Shift-Tab moves back"
        );
    }
    visual.simulate_keystrokes("tab");
    visual.run_until_parked();
    visual.simulate_keystrokes("tab");
    visual.run_until_parked();
    assert_eq!(
        holder(&mut visual, &shell),
        "q",
        "the list wraps: Tab from the last field returns to the first"
    );
    visual.simulate_keystrokes("shift-tab");
    visual.run_until_parked();
    assert_eq!(
        holder(&mut visual, &shell),
        "go",
        "and Shift-Tab from the first returns to the last"
    );
}

/// A view with one field keeps it under Tab (panel-controls).
#[gpui::test]
fn a_views_only_field_keeps_the_keyboard_under_tab(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view(cx, ASKING_VIEW);
    let mut visual = field_keys_on_rooted(&shell, cx);
    click_the_field(&mut visual);
    assert_eq!(holder(&mut visual, &shell), "q");
    for key in ["tab", "shift-tab"] {
        visual.simulate_keystrokes(key);
        visual.run_until_parked();
        assert_eq!(
            holder(&mut visual, &shell),
            "q",
            "{key} on a view's only field leaves the keyboard there"
        );
    }
}

/// Enter leaves the field holding the keyboard and emits one
/// submit under the Kit Root (panel-controls).
#[gpui::test]
fn enter_keeps_the_keyboard_and_emits_one_submit_under_the_kit_root(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_over_field_owner(cx, &[]);
    let mut visual = rail_on_rooted(&shell, cx);
    click_the_field(&mut visual);
    visual.simulate_input("ab");
    visual.run_until_parked();
    let change = next_echo(&mut visual, &shell, &[]).expect("the keystrokes' echo lands");
    assert_eq!(
        change,
        "element_id kind slot surface value | input:change | q | - | ab"
    );
    press_enter(&mut visual);
    assert_eq!(
        holder(&mut visual, &shell),
        "q",
        "Enter moves no focus: the field keeps the keyboard"
    );
    assert_eq!(
        next_echo(&mut visual, &shell, std::slice::from_ref(&change)).as_deref(),
        Some("element_id kind slot surface value | input:submit | q | - | ab"),
        "one Enter, one submit"
    );
    ping(&shell, cx);
    assert!(
        drain_until(&mut visual, &shell, |shell| channel_stands(
            shell, "owner", "pinged"
        )),
        "the command behind the Enter was served"
    );
    cx.update(|cx| {
        assert!(
            shell.read(cx).pending_dialog.is_none(),
            "no echo beyond the submit"
        );
    });
}

/// Escape leaves no field holding the keyboard, and keeps the text
/// (panel-controls): a paneless shell has no pane to hand it to,
/// so the keyboard blurs.
#[gpui::test]
fn escape_leaves_no_field_holding_the_keyboard_and_keeps_the_text(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view(cx, FIELD_VIEW);
    let mut visual = rail_on_rooted(&shell, cx);
    click_the_field(&mut visual);
    visual.simulate_input("bra");
    visual.run_until_parked();
    assert_eq!(holder(&mut visual, &shell), "q");
    visual.simulate_keystrokes("escape");
    visual.run_until_parked();
    assert_eq!(
        holder(&mut visual, &shell),
        "none",
        "Escape hands the keyboard off the rail"
    );
    cx.update(|cx| {
        assert_eq!(
            field_text(shell.read(cx), cx, &field_key()),
            Some("bra".to_owned()),
            "and the text stands"
        );
    });
}

/// A focused field whose view stops painting hands the keyboard on
/// and keeps its text (panel-controls): the rail's gate off between
/// frames, and a view the section list hides.
#[gpui::test]
fn a_focused_field_whose_view_stops_painting_hands_the_keyboard_on_and_keeps_its_text(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view(cx, FIELD_VIEW);
    let mut visual = rail_on_rooted(&shell, cx);
    click_the_field(&mut visual);
    visual.simulate_input("bra");
    visual.run_until_parked();
    assert_eq!(holder(&mut visual, &shell), "q");

    // The gate off between frames: the rail leaves.
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = false));
    draw_a_frame(&mut visual);
    assert!(!section_paints(&mut visual), "the rail left");
    assert_eq!(
        holder(&mut visual, &shell),
        "none",
        "the keyboard went with the rail"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_enabled = true));
    draw_a_frame(&mut visual);
    assert!(section_paints(&mut visual), "the rail is back");

    // A view the section list hides.
    click_the_field(&mut visual);
    assert_eq!(holder(&mut visual, &shell), "q");
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell.config.panel_rail_sections = Some(Vec::new());
        });
    });
    draw_a_frame(&mut visual);
    assert!(!section_paints(&mut visual), "the list hides the view");
    assert_eq!(
        holder(&mut visual, &shell),
        "none",
        "the keyboard went with the section"
    );
    cx.update(|cx| shell.update(cx, |shell, _| shell.config.panel_rail_sections = None));
    draw_a_frame(&mut visual);
    assert!(section_paints(&mut visual), "the section is back");
    cx.update(|cx| {
        assert_eq!(
            field_text(shell.read(cx), cx, &field_key()),
            Some("bra".to_owned()),
            "with its text"
        );
    });
}
/// A click anywhere in a field gives it the keyboard
/// (panel-controls), the Kit frame's padding included: the Kit's
/// frame tracks a focus handle of its own, so a click on its
/// padding would leave the field looking focused and taking no
/// text.
#[gpui::test]
fn a_click_on_a_fields_frame_padding_still_gives_the_field_the_keyboard(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(gpui_component::init);
    let shell = shell_with_a_view(cx, FIELD_VIEW);
    let mut visual = rail_on(&shell, cx);
    let key = field_key();
    let frame = visual
        .debug_bounds("panel-input-search-q")
        .expect("the field painted");
    let mut typed = String::new();
    for (name, corner) in [
        ("top-left", gpui::point(px(2.), px(2.))),
        (
            "bottom-right",
            gpui::point(frame.size.width - px(2.), frame.size.height - px(2.)),
        ),
        (
            "left edge, mid-height",
            gpui::point(px(2.), frame.size.height / 2.),
        ),
        (
            "right edge, mid-height",
            gpui::point(frame.size.width - px(2.), frame.size.height / 2.),
        ),
    ] {
        visual.simulate_click(
            gpui::point(frame.origin.x + corner.x, frame.origin.y + corner.y),
            gpui::Modifiers::default(),
        );
        visual.run_until_parked();
        assert_eq!(
            holder(&mut visual, &shell),
            "q",
            "a click two pixels in from the {name} gives the field the keyboard"
        );
        visual.simulate_input("a");
        visual.run_until_parked();
        typed.push('a');
        assert_eq!(
            cx.update(|cx| field_text(shell.read(cx), cx, &key)),
            Some(typed.clone()),
            "and the typing lands ({name})"
        );
    }
}

use super::*;
// --- event-hooks Task EH1: the engine funnel into the Lua bus ---

/// A scratch plugins dir holding one probe script — the lua-host
/// tests' own `TempDir` shape (std only, unique per test, removed on
/// drop even when an assertion fails).
struct PluginsDir(std::path::PathBuf);

impl PluginsDir {
    fn new(tag: &str, script: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let unique = format!(
            "dropterm-eh-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        );
        let path = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(path.join("probe")).expect("create scratch plugin dir");
        std::fs::write(path.join("probe").join("plugin.lua"), script).expect("write probe script");
        Self(path)
    }
}

impl Drop for PluginsDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// Collect the host's log lines until one matches `wanted` (everything
/// seen, the match included) or five seconds pass. The pane holds only
/// the inlet handle — the outbound drain stays with the host's owner —
/// so this polls `try_event` on the test thread; the host thread never
/// touches gpui, and neither does this loop.
fn lua_lines_until(
    host: &dropterm::core::lua_host::LuaHost,
    wanted: impl Fn(&str) -> bool,
) -> Vec<String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut lines = Vec::new();
    while std::time::Instant::now() < deadline {
        while let Some(event) = host.try_event() {
            if let dropterm::core::lua_host::HostEvent::Log(line) = event {
                if wanted(&line) {
                    lines.push(line);
                    return lines;
                }
                // keep non-matching lines as evidence for the asserts
                // that follow
                lines.push(line);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    lines
}

/// Boot a quiet pane (`sleep` — the PTY produces nothing, so the
/// funnel is driven purely by injected engine events). The boot rides
/// the pump hand-off (pty-gate-harness): no pump task exists, and the
/// trayed receiver comes back with the pane.
fn boot_quiet_pane(
    cx: &mut gpui::TestAppContext,
) -> (
    gpui::Entity<TerminalPane>,
    mpsc::UnboundedReceiver<(TabId, TermEvent)>,
) {
    let config = request_config();
    let _handoff = PanePumpHandoff::arm();
    let (_terminal, pane) = cx
        .update(|cx| {
            let request = PaneRequest {
                program: "/bin/sleep".to_string(),
                args: vec!["60".to_string()],
                cwd: None,
                env: std::collections::HashMap::default(),
                spawned_as: "sh".to_string(),
                profile_id: None,
                spawn_wsl: None,
                appearance: PaneAppearance {
                    colors: boot_colors(&config, &[]),
                    font_size: config.font_size,
                    scrollback: config.scrollback_lines,
                    font_name: config.font_name.clone(),
                    opacity: config.opacity,
                },
            };
            boot_pane(cx, &config, request, None, TabId(0), None)
        })
        .expect("boot the quiet pane");
    let events = take_boot_events();
    (pane, events)
}

/// The probe script every delivery test shares: one handler per engine
/// name, each printing its payload fields (`nil` fields absent — the
/// minimal-payload pin reads the exact shape through the print).
const EH_PROBE: &str = r"
local function say(tag, p, keys)
    local parts = {tag}
    for _, k in ipairs(keys) do
        local v = p[k]
        if v ~= nil then parts[#parts + 1] = k .. '=' .. tostring(v) end
    end
    print(table.concat(parts, ' '))
end
local d = require('dropterm')
d.on('bell', function(p) say('EH bell', p, {'tab'}) end)
d.on('title', function(p) say('EH title', p, {'tab', 'title'}) end)
d.on('title-reset', function(p) say('EH title-reset', p, {'tab'}) end)
d.on('child-exit', function(p) say('EH child-exit', p, {'tab', 'code'}) end)
d.on('command-started', function(p) say('EH command-started', p, {'tab'}) end)
d.on('user-var-changed', function(p) say('EH user', p, {'tab', 'name', 'value'}) end)
d.on('exit', function(p) say('EH exit', p, {'tab'}) end)
";

/// A `File=` body carrying a tiny PNG, the engine's image tests' own
/// shape: `name=<base64 name>:<base64 payload>`.
fn tiny_png_file_body() -> Vec<Vec<u8>> {
    use base64::Engine as _;

    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 60, 60, 255]))
        .write_to(&mut png, image::ImageFormat::Png)
        .expect("encode the test png");
    let wire = base64::engine::general_purpose::STANDARD.encode(png.into_inner());
    let mut name = b"name=aGk=".to_vec();
    name.push(b':');
    name.extend_from_slice(wire.as_bytes());
    vec![b"File=inline=1".to_vec(), b"width=4".to_vec(), name]
}

#[gpui::test]
fn a_set_user_var_report_forwards_name_and_value(cx: &mut gpui::TestAppContext) {
    // OSC 1337 SetUserVar onto the bus: the arm parses the fork's
    // slices and forwards the report as `user-var-changed` with the tab
    // and the decoded value. `ZGVwbG95aW5n` is `deploying`.
    let dir = PluginsDir::new("uservar", EH_PROBE);
    let host = dropterm::core::lua_host::LuaHost::new(dir.0.clone());
    let (pane, _events) = boot_quiet_pane(cx);
    cx.update(|cx| pane.update(cx, |pane, _| pane.set_lua_bus(host.handle())));
    cx.update(|cx| {
        pane.update(cx, |pane, cx| {
            pane.on_event(
                TermEvent::InlineImage(vec![b"SetUserVar=NOTE=ZGVwbG95aW5n".to_vec()]),
                cx,
            );
        });
    });
    let lines = lua_lines_until(&host, |line| {
        line.contains("EH user tab=0 name=NOTE value=deploying")
    });
    assert!(
        lines
            .iter()
            .any(|line| line.contains("EH user tab=0 name=NOTE value=deploying")),
        "the report must reach the handler with tab, name and value; saw {lines:?}"
    );
}

#[gpui::test]
fn an_empty_value_is_delivered_as_the_empty_string(cx: &mut gpui::TestAppContext) {
    // An empty base64 body is the empty string delivered, the plugin's
    // own clear: the payload key stands, with nothing after it.
    let dir = PluginsDir::new("uservarclear", EH_PROBE);
    let host = dropterm::core::lua_host::LuaHost::new(dir.0.clone());
    let (pane, _events) = boot_quiet_pane(cx);
    cx.update(|cx| pane.update(cx, |pane, _| pane.set_lua_bus(host.handle())));
    cx.update(|cx| {
        pane.update(cx, |pane, cx| {
            pane.on_event(
                TermEvent::InlineImage(vec![b"SetUserVar=NOTE=".to_vec()]),
                cx,
            );
        });
    });
    let lines = lua_lines_until(&host, |line| {
        line.contains("EH user tab=0 name=NOTE value=")
    });
    let value = lines
        .iter()
        .find_map(|line| line.split("EH user tab=0 name=NOTE value=").nth(1))
        .map(str::trim_end);
    assert_eq!(
        value,
        Some(""),
        "the empty body is delivered as the empty string; saw {lines:?}"
    );
}

#[gpui::test]
fn a_file_body_reaches_the_engine_image_note_and_forwards_nothing(cx: &mut gpui::TestAppContext) {
    // The arm's third way: a body of the image grammar still takes the
    // engine's image note, seen as the placed pixels in the store, and
    // no handler hears a var. The bell ends the wait.
    let dir = PluginsDir::new("filebody", EH_PROBE);
    let host = dropterm::core::lua_host::LuaHost::new(dir.0.clone());
    let (pane, _events) = boot_quiet_pane(cx);
    cx.update(|cx| pane.update(cx, |pane, _| pane.set_lua_bus(host.handle())));
    cx.update(|cx| {
        pane.update(cx, |pane, cx| {
            pane.on_event(TermEvent::InlineImage(tiny_png_file_body()), cx);
            pane.on_event(TermEvent::Bell, cx);
        });
    });
    let lines = lua_lines_until(&host, |line| line.contains("EH bell"));
    assert!(
        lines.iter().any(|line| line.contains("EH bell tab=0")),
        "the funnel is alive; saw {lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.contains("EH user")),
        "a File= body must forward no var; saw {lines:?}"
    );
    cx.update(|cx| {
        pane.update(cx, |pane, _| {
            let placed = pane
                .terminal
                .lock()
                .expect("engine lock")
                .images
                .lock()
                .unwrap()
                .get(1)
                .is_some();
            assert!(
                placed,
                "the File= body must still place its image through the arm"
            );
        });
    });
}

#[gpui::test]
fn a_refused_report_forwards_nothing(cx: &mut gpui::TestAppContext) {
    // Two refused reports, one on each side of the grammar: a name with
    // a space, and a body that is not base64. The refusal line is a
    // println!, which the harness cannot read back on a stable
    // toolchain, so the leg is pinned as no event line. The bell ends
    // the wait, and a good report after it still delivers.
    let dir = PluginsDir::new("uservarrefused", EH_PROBE);
    let host = dropterm::core::lua_host::LuaHost::new(dir.0.clone());
    let (pane, _events) = boot_quiet_pane(cx);
    cx.update(|cx| pane.update(cx, |pane, _| pane.set_lua_bus(host.handle())));
    cx.update(|cx| {
        pane.update(cx, |pane, cx| {
            pane.on_event(
                TermEvent::InlineImage(vec![b"SetUserVar=NO TE=dmFsdWU=".to_vec()]),
                cx,
            );
            pane.on_event(
                TermEvent::InlineImage(vec![b"SetUserVar=NOTE=not*base64".to_vec()]),
                cx,
            );
            pane.on_event(TermEvent::Bell, cx);
        });
    });
    let lines = lua_lines_until(&host, |line| line.contains("EH bell"));
    assert!(
        lines.iter().any(|line| line.contains("EH bell tab=0")),
        "the funnel is alive; saw {lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.contains("EH user")),
        "a refused report must forward nothing; saw {lines:?}"
    );
    cx.update(|cx| {
        pane.update(cx, |pane, cx| {
            pane.on_event(
                TermEvent::InlineImage(vec![b"SetUserVar=NOTE=aGk=".to_vec()]),
                cx,
            );
        });
    });
    let after = lua_lines_until(&host, |line| {
        line.contains("EH user tab=0 name=NOTE value=hi")
    });
    assert!(
        after
            .iter()
            .any(|line| line.contains("EH user tab=0 name=NOTE value=hi")),
        "the funnel must carry on past a refusal; saw {after:?}"
    );
}

#[gpui::test]
fn the_six_engine_events_reach_registered_lua_handlers(cx: &mut gpui::TestAppContext) {
    // EH1's headless pin, against the real vendored interpreter
    // through the real channels: each tapped arm forwards with the
    // minimal payload — the pane's opaque tab id, plus the one
    // event-specific field where there is one.
    let dir = PluginsDir::new("six", EH_PROBE);
    let host = dropterm::core::lua_host::LuaHost::new(dir.0.clone());
    let (pane, _events) = boot_quiet_pane(cx);
    cx.update(|cx| pane.update(cx, |pane, _| pane.set_lua_bus(host.handle())));
    cx.update(|cx| {
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::Bell, cx));
        pane.update(cx, |pane, cx| {
            pane.on_event(TermEvent::Title("probe one".into()), cx);
        });
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::ResetTitle, cx));
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::PromptExit(7), cx));
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::CommandStart, cx));
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::Exit, cx));
    });
    let lines = lua_lines_until(&host, |line| line.contains("EH exit"));
    for want in [
        "EH bell tab=0",
        "EH title tab=0 title=probe one",
        "EH title-reset tab=0",
        "EH child-exit tab=0 code=7",
        "EH command-started tab=0",
        "EH exit tab=0",
    ] {
        assert!(
            lines.iter().any(|line| line.contains(want)),
            "the funnel missed {want:?} — saw {lines:?}"
        );
    }
}

#[gpui::test]
fn command_start_forwards_every_mark_and_the_note_still_runs(cx: &mut gpui::TestAppContext) {
    // Every 133;C mark is a new command, so the forward carries no
    // change gate — two marks forward twice — and the arm's engine
    // note still flips the zone: an A mark first puts it in-prompt,
    // the two C marks must leave it in-command.
    let dir = PluginsDir::new("cmdstart", EH_PROBE);
    let host = dropterm::core::lua_host::LuaHost::new(dir.0.clone());
    let (pane, _events) = boot_quiet_pane(cx);
    cx.update(|cx| pane.update(cx, |pane, _| pane.set_lua_bus(host.handle())));
    cx.update(|cx| {
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::PromptStart, cx));
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::CommandStart, cx));
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::CommandStart, cx));
    });
    let first = lua_lines_until(&host, |line| line.contains("EH command-started tab=0"));
    let second = lua_lines_until(&host, |line| line.contains("EH command-started tab=0"));
    let marks: Vec<String> = first
        .iter()
        .chain(second.iter())
        .filter(|line| line.contains("EH command-started"))
        .cloned()
        .collect();
    assert_eq!(
        marks.len(),
        2,
        "two marks must forward twice, no change gate — saw {marks:?}"
    );
    cx.update(|cx| {
        pane.update(cx, |pane, _| {
            let zone = pane.terminal.lock().expect("engine lock").prompt_zone();
            assert_eq!(
                format!("{zone:?}"),
                "InCommand",
                "the arm's engine note must still run beside the forward"
            );
        });
    });
}

#[gpui::test]
fn the_prompt_start_mark_stays_engine_only(cx: &mut gpui::TestAppContext) {
    // The owner's reversal covers the command-start mark alone (the
    // zone-marks comment): the prompt-start mark stays an engine
    // note. The probe registers the plausible prompt names anyway —
    // if the mark ever grew a forward under any of them, the line
    // would show.
    let script = r"
local d = require('dropterm')
for _, name in ipairs({'prompt-start', 'prompt-started', 'prompt'}) do
    d.on(name, function(p) print('EH ' .. name .. ' tab=' .. tostring(p.tab)) end)
end
d.on('bell', function(p) print('EH bell tab=' .. tostring(p.tab)) end)
";
    let dir = PluginsDir::new("promptonly", script);
    let host = dropterm::core::lua_host::LuaHost::new(dir.0.clone());
    let (pane, _events) = boot_quiet_pane(cx);
    cx.update(|cx| pane.update(cx, |pane, _| pane.set_lua_bus(host.handle())));
    cx.update(|cx| {
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::PromptStart, cx));
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::Bell, cx));
    });
    let lines = lua_lines_until(&host, |line| line.contains("EH bell"));
    assert!(
        !lines.iter().any(|line| line.contains("EH prompt")),
        "the prompt-start mark must forward nothing — saw {lines:?}"
    );
}

#[gpui::test]
fn title_forwards_are_change_gated(cx: &mut gpui::TestAppContext) {
    // Title reports fire on every prompt; the tap speaks only when
    // the latched title moves. The exact sequence pin: a repeat of
    // the standing title forwards nothing, a different one does, a
    // reset forwards once (the second reset is already standing at
    // None), and a re-set after the clear forwards again.
    let dir = PluginsDir::new("gated", EH_PROBE);
    let host = dropterm::core::lua_host::LuaHost::new(dir.0.clone());
    let (pane, _events) = boot_quiet_pane(cx);
    cx.update(|cx| pane.update(cx, |pane, _| pane.set_lua_bus(host.handle())));
    cx.update(|cx| {
        for title in ["alpha", "alpha", "beta"] {
            pane.update(cx, |pane, cx| {
                pane.on_event(TermEvent::Title(title.into()), cx);
            });
        }
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::ResetTitle, cx));
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::ResetTitle, cx));
        pane.update(cx, |pane, cx| {
            pane.on_event(TermEvent::Title("alpha".into()), cx);
        });
    });
    let through_reset = lua_lines_until(&host, |line| line.contains("EH title-reset"));
    let after_reset = lua_lines_until(&host, |line| line.contains("EH title tab=0 title=alpha"));
    let seq: Vec<String> = through_reset
        .iter()
        .chain(after_reset.iter())
        .filter_map(|line| line.split("EH ").nth(1))
        .map(str::to_owned)
        .collect();
    assert_eq!(
        seq,
        [
            "title tab=0 title=alpha",
            "title tab=0 title=beta",
            "title-reset tab=0",
            "title tab=0 title=alpha",
        ],
        "the change gate must forward exactly the four real changes — saw {through_reset:?} {after_reset:?}"
    );
}

#[gpui::test]
fn a_gate_closed_pane_forwards_nothing_into_the_channel(cx: &mut gpui::TestAppContext) {
    // A pane handed no inlet sends nothing: its events never reach
    // the channel, so the host stays dormant and its channel never
    // even materializes. Engine events arrive constantly; nobody
    // drains a channel whose host never spawned. The shell no longer
    // closes this gate itself (panel-bands decision 11 stands the bus
    // in every session); the pane's own rule is what this pins.
    let dir = PluginsDir::new("closed", EH_PROBE);
    let host = dropterm::core::lua_host::LuaHost::new(dir.0.clone());
    let (pane, _events) = boot_quiet_pane(cx);
    // no set_lua_bus — the gate closed at the shell's handoff
    cx.update(|cx| {
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::Bell, cx));
        pane.update(cx, |pane, cx| {
            pane.on_event(TermEvent::Title("alpha".into()), cx);
        });
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::CommandStart, cx));
        pane.update(cx, |pane, cx| {
            pane.on_event(
                TermEvent::InlineImage(vec![b"SetUserVar=NOTE=aGk=".to_vec()]),
                cx,
            );
        });
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::Exit, cx));
    });
    assert!(
        !host.spawned(),
        "engine events on a gate-closed pane must never reach the channel"
    );
}

#[gpui::test]
fn unregistered_engine_events_dispatch_to_nobody(cx: &mut gpui::TestAppContext) {
    // The bus contract: an event nobody registered for dispatches to
    // nobody, silently — no log line per event. The probe registers
    // only a title handler; exit and bell flow past unheard, and the
    // registered sibling still gets its own delivery afterwards.
    let script = r"
local d = require('dropterm')
d.on('title', function(p) print('EH title tab=' .. tostring(p.tab) .. ' title=' .. tostring(p.title)) end)
";
    let dir = PluginsDir::new("unregistered", script);
    let host = dropterm::core::lua_host::LuaHost::new(dir.0.clone());
    let (pane, _events) = boot_quiet_pane(cx);
    cx.update(|cx| pane.update(cx, |pane, _| pane.set_lua_bus(host.handle())));
    cx.update(|cx| {
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::Exit, cx));
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::Bell, cx));
        pane.update(cx, |pane, cx| {
            pane.on_event(TermEvent::Title("quiet probe".into()), cx);
        });
    });
    let lines = lua_lines_until(&host, |line| {
        line.contains("EH title tab=0 title=quiet probe")
    });
    assert!(
        !lines
            .iter()
            .any(|line| line.contains("EH exit") || line.contains("EH bell")),
        "unregistered names must dispatch to nobody — saw {lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.contains("raised")),
        "delivery to a registered handler must not raise — saw {lines:?}"
    );
}

#[gpui::test]
fn a_raising_handler_costs_one_line_and_events_still_deliver(cx: &mut gpui::TestAppContext) {
    // The runtime's one-line discipline through the funnel: a raising
    // handler costs exactly one log line, its registered sibling on
    // the same event still runs, and the next event delivers
    // afterwards — the terminal and the bus carry on.
    let script = r"
local d = require('dropterm')
d.on('bell', function() error('boom') end)
d.on('bell', function(p) print('EH sibling tab=' .. tostring(p.tab)) end)
d.on('title', function(p) print('EH title tab=' .. tostring(p.tab) .. ' title=after') end)
";
    let dir = PluginsDir::new("raising", script);
    let host = dropterm::core::lua_host::LuaHost::new(dir.0.clone());
    let (pane, _events) = boot_quiet_pane(cx);
    cx.update(|cx| pane.update(cx, |pane, _| pane.set_lua_bus(host.handle())));
    cx.update(|cx| {
        pane.update(cx, |pane, cx| pane.on_event(TermEvent::Bell, cx));
    });
    let lines = lua_lines_until(&host, |line| line.contains("EH sibling tab=0"));
    assert_eq!(
        lines.iter().filter(|line| line.contains("raised")).count(),
        1,
        "the raise costs exactly one line — saw {lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("a handler for 'bell' raised:") && line.contains("boom")),
        "the one line names the event and the error — saw {lines:?}"
    );
    cx.update(|cx| {
        pane.update(cx, |pane, cx| {
            pane.on_event(TermEvent::Title("after".into()), cx);
        });
    });
    let after = lua_lines_until(&host, |line| line.contains("EH title tab=0 title=after"));
    assert!(
        after
            .iter()
            .any(|line| line.contains("EH title tab=0 title=after")),
        "the next event still delivers after a raise — saw {after:?}"
    );
}

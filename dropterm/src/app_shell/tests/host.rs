use super::*;

/// Whether the shell's plugin host is still dormant: no tick sent
/// it a command, so none of its reports can have notified.
pub(super) fn host_dormant(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) -> bool {
    cx.update(|_window, cx| !shell.read(cx).lua_host.spawned())
}

/// Whether the shell's host drained a channel named `name` open.
pub(super) fn channel_stands(shell: &Shell, plugin: &str, name: &str) -> bool {
    output_seats(shell)
        .iter()
        .any(|(owner, channel)| owner == plugin && channel == name)
}

/// One pump whose returned window actions apply at the tick's
/// App-level point — the test-side twin of the production tick's
/// apply loop, so intent execution sees the live-surface
/// registry it guards.
pub(super) fn pump_and_apply(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) {
    let pumped = cx.update(|_window, cx| shell.update(cx, Shell::pump));
    let actions = pumped.actions;
    cx.update(|_, cx| {
        for action in actions {
            apply_action(cx, shell, action);
        }
    });
}

/// The plugin's `go` event over the real host.
pub(super) fn run_go(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "go".to_owned(),
                    payload: serde_json::json!({}),
                });
        });
    });
}

/// Drain the host and re-ask until `until` holds or its deadline
/// passes, the pump's startup mark waking the host first.
pub(super) fn settle_tab_asks(
    cx: &gpui::TestAppContext,
    shell: &Entity<Shell>,
    until: impl Fn() -> bool,
    what: &str,
) {
    cx.update(|cx| shell.update(cx, Shell::pump));
    let deadline = Instant::now() + Duration::from_secs(5);
    while !until() && Instant::now() < deadline {
        cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                shell.drain_lua_host(cx);
                Shell::sync_tab_titles(shell, cx);
            });
        });
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(until(), "{what}");
}

/// Queue a wake behind whatever the test just did. The host is
/// serial and the drain reads in arrival order, so once the wake's
/// channel stands everything queued before it was served.
pub(super) fn wake_the_host(shell: &Entity<Shell>, cx: &mut gpui::TestAppContext, n: u32) {
    cx.update(|cx| {
        shell.update(cx, |shell, _| {
            shell
                .lua_host
                .send(dropterm::core::lua_host::HostCommand::Emit {
                    event: "wake".to_owned(),
                    payload: serde_json::json!({ "n": n }),
                });
        });
    });
}

/// The sentinel every channel fixture opens last.
pub(super) const OUTPUT_SENTINEL: &str = "zz-sentinel";

/// Drain the shell's host one event at a time until `settled` holds, or
/// the deadline passes (returns whether it held). Checking `settled`
/// after each event prevents a later queued event from undoing a
/// transient state (such as a parked wake before its reload report)
/// within the same drain call. A channel event has no reply to wait
/// for, so each fixture ends by opening a sentinel channel: the host
/// is serial and the drain reads in arrival order, so once the
/// sentinel stands every earlier event has landed.
pub(super) fn drain_until(
    cx: &mut gpui::TestAppContext,
    shell: &Entity<Shell>,
    mut settled: impl FnMut(&Shell) -> bool,
) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let held = cx.update(|cx| {
            shell.update(cx, |shell, cx| {
                loop {
                    if settled(shell) {
                        return true;
                    }
                    if !shell.drain_one_lua_host_event(cx) {
                        return false;
                    }
                }
            })
        });
        if held || Instant::now() >= deadline {
            return held;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// One channel's lines as the store holds them — `None` when no
/// such channel stands.
pub(super) fn output_lines(shell: &Shell, plugin: &str, name: &str) -> Option<Vec<String>> {
    shell
        .output_channels
        .sections()
        .find(|section| section.plugin == plugin && section.name == name)
        .map(|section| section.lines.to_vec())
}

/// The seats the shell's channel store holds, in creation order.
pub(super) fn output_seats(shell: &Shell) -> Vec<(String, String)> {
    shell
        .output_channels
        .sections()
        .map(|section| (section.plugin.to_owned(), section.name.to_owned()))
        .collect()
}

pub(super) fn sentinel_stands(shell: &Shell) -> bool {
    output_seats(shell)
        .iter()
        .any(|(_, name)| name == OUTPUT_SENTINEL)
}

/// Drain the shell's Lua log lines until one matches `wanted`
/// (everything seen, the match included) or five seconds pass —
/// the same poll-and-sleep the view tests use, through the
/// windowed context the shell reads need.
pub(super) fn shell_lua_lines_until(
    shell: &Entity<Shell>,
    cx: &mut gpui::VisualTestContext,
    wanted: impl Fn(&str) -> bool,
) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut lines = Vec::new();
    while Instant::now() < deadline {
        let mut batch = Vec::new();
        cx.update(|_window, cx| {
            let shell = shell.read(cx);
            while let Some(event) = shell.lua_host.try_event() {
                if let dropterm::core::lua_host::HostEvent::Log(line) = event {
                    batch.push(line);
                }
            }
        });
        let hit = batch.iter().any(|line| wanted(line));
        lines.extend(batch);
        if hit {
            return lines;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    lines
}

/// Send the host its first work item, so the thread boots and the
/// startup plugins load.
pub(super) fn wake_host(cx: &mut App, shell: &Entity<Shell>) {
    shell.update(cx, |shell, _| {
        shell
            .lua_host
            .send(dropterm::core::lua_host::HostCommand::Emit {
                event: "wake".to_owned(),
                payload: serde_json::json!({}),
            });
    });
}

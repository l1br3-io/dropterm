use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use crate::core::clipboard::tests::{FakeStep, FakeWatch};
use crate::core::links::{LinkHit, LinkKind, LinkVia};
use crate::core::tabs::TabLabel;

use super::*;

/// A per-test scratch directory under the system temp dir with a
/// process- and test-unique name, removed (best-effort) on drop
/// even when an assertion fails. Std only — no dev-dependency.
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let unique = format!(
            "dropterm-lua-host-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        );
        let path = std::env::temp_dir().join(unique);
        fs::create_dir_all(&path).expect("create scratch dir");
        Self(path)
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// The `require('dropterm')` line every fixture script opens
/// with.
const PORT: &str = "local d = require('dropterm')";

/// The ceiling for waits that end on a specific line (a timeout
/// firing, a watcher's reaction): generous next to the ~1s the
/// hard cap takes, so scheduling slack never flakes the suite.
const LONG_WAIT: Duration = Duration::from_secs(5);

/// Write one fixture script as the dir-per-plugin layout: the
/// `name.lua` argument names the plugin (`hello.lua` is the
/// `hello` dir), the script lands at `plugins/<id>/plugin.lua` —
/// every fixture is a manifest-less dir, so it scans eager exactly
/// like the loose files did before the break.
fn script(dir: &TempDir, name: &str, text: &str) {
    let id = name.strip_suffix(".lua").unwrap_or(name);
    let plugin_dir = dir.join(id);
    fs::create_dir_all(&plugin_dir).expect("create plugin dir");
    fs::write(plugin_dir.join("plugin.lua"), text).expect("write fixture script");
}

/// Collect the host's log lines until it goes quiet (200 ms with
/// no event): the host thread works asynchronously off its
/// command channel, so a test reads its whole reaction to a
/// command by draining to the silence — a bounded wait on the
/// channel, never a fixed sleep. Non-log events (the query
/// surfaces' replies) pass through unread.
fn logs_until_quiet(host: &LuaHost) -> Vec<String> {
    let mut lines = Vec::new();
    loop {
        match host.events.recv_timeout(Duration::from_millis(200)) {
            Ok(HostEvent::Log(line)) => lines.push(line),
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return lines,
        }
    }
}

/// Collect the host's log lines until one matches `wanted`
/// (everything collected so far, the match included) or `timeout`
/// passes. The quiet-window drain above cannot bridge the gap
/// between the soft bound and the hard cap — 900 ms of expected
/// silence — so the runaway tests wait for the line that ends the
/// phase instead of waiting for silence.
fn logs_until(host: &LuaHost, wanted: impl Fn(&str) -> bool, timeout: Duration) -> Vec<String> {
    let mut lines = Vec::new();
    let deadline = Instant::now() + timeout;
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        match host.events.recv_timeout(remaining) {
            Ok(HostEvent::Log(line)) => {
                if wanted(&line) {
                    lines.push(line);
                    return lines;
                }
                lines.push(line);
            }
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return lines,
        }
    }
    lines
}

/// Collect the host's events until one matches `wanted` (the
/// match included) or `timeout` passes — the query surfaces'
/// companion to [`logs_until`]: a reply is read by waiting for
/// the reply, never for silence.
fn events_until(
    host: &LuaHost,
    wanted: impl Fn(&HostEvent) -> bool,
    timeout: Duration,
) -> Vec<HostEvent> {
    let mut events = Vec::new();
    let deadline = Instant::now() + timeout;
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        match host.events.recv_timeout(remaining) {
            Ok(event) => {
                if wanted(&event) {
                    events.push(event);
                    return events;
                }
                events.push(event);
            }
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return events,
        }
    }
    events
}

/// Collect the host's events until it goes quiet (200 ms with no
/// event) — the whole reaction, replies and lines together.
fn events_until_quiet(host: &LuaHost) -> Vec<HostEvent> {
    let mut events = Vec::new();
    loop {
        match host.events.recv_timeout(Duration::from_millis(200)) {
            Ok(event) => events.push(event),
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return events,
        }
    }
}

fn emit(host: &LuaHost, event: &str) {
    host.send(HostCommand::Emit {
        event: event.to_owned(),
        payload: serde_json::json!({}),
    });
}

/// Send one tab-chips ask under `token`.
fn ask_chips(host: &LuaHost, token: u64, tabs: &[TabChipsAsk]) {
    host.send(HostCommand::QueryTabChips {
        token,
        tabs: tabs.to_vec(),
    });
}

/// Send one link ask under `token`: a tagged link for `url`,
/// clicked on `tab`, its wait ending one soft bound from now, the
/// shape the shell sends. The shape every chain test asks with.
fn ask_link(host: &LuaHost, token: u64, tab: u32, url: &str) {
    ask_link_by(host, token, tab, url, Instant::now() + SOFT_BOUND);
}

/// [`ask_link`] with the deadline named: one sent already spent is
/// the ask a busy host reaches late.
fn ask_link_by(host: &LuaHost, token: u64, tab: u32, url: &str, deadline: Instant) {
    host.send(HostCommand::LinkOpen {
        token,
        tab,
        link: LinkAsk {
            hit: LinkHit {
                kind: LinkKind::Tagged,
                url: url.to_owned(),
                text: url.to_owned(),
                path: None,
                line: None,
                col: None,
            },
            via: LinkVia::Click,
        },
        deadline,
    });
}

/// Send one tab rows ask under `token`.
fn ask_rows(host: &LuaHost, token: u64, tabs: &[TabRowsAsk]) {
    host.send(HostCommand::QueryTabRows {
        token,
        tabs: tabs.to_vec(),
    });
}

/// Send one tab-title ask under `token`.
fn ask_titles(host: &LuaHost, token: u64, tabs: &[(u32, &str)]) {
    host.send(HostCommand::QueryTabTitles {
        token,
        tabs: tabs
            .iter()
            .map(|&(tab, title)| TabTitleAsk {
                tab,
                title: title.to_owned(),
                cwd: None,
                profile: None,
            })
            .collect(),
    });
}

/// A log line without the host's `dropterm: plugins: ` prefix.
fn bare(line: &str) -> &str {
    line.strip_prefix("dropterm: plugins: ").unwrap_or(line)
}

/// Log lines without the host's prefix.
fn bare_lines<'a>(lines: impl IntoIterator<Item = &'a String>) -> Vec<&'a str> {
    lines.into_iter().map(|line| bare(line)).collect()
}

/// One ask row by hand: the tab and its raw report, with neither
/// a folder nor a profile name nor a label.
fn chips_row(tab: u32, title: &str) -> TabChipsAsk {
    TabChipsAsk {
        tab,
        title: title.to_owned(),
        cwd: None,
        profile: None,
        label: None,
    }
}

/// The sync report a command's registration must produce, or
/// `None` when no report landed.
fn command_sync(events: &[HostEvent]) -> Option<Vec<CommandRow>> {
    events.iter().find_map(|event| match event {
        HostEvent::CommandsSync { commands } => Some(commands.clone()),
        _ => None,
    })
}

/// A plugin whose one command prints the ctx keys it saw, sorted,
/// and the site's three values beside the tab.
fn ctx_script() -> String {
    format!(
        "{PORT}\n\
             local function show(p)\n\
               local names = {{}}\n\
               for key in pairs(p) do names[#names + 1] = key end\n\
               table.sort(names)\n\
               print('ctx ' .. table.concat(names, ','))\n\
             print('site ' .. tostring(p.tab) .. '|' .. tostring(p.selection) .. '|' .. tostring(p.word) .. '|' .. tostring(p.cwd))\n\
             end\n\
             d.command('show', 'Show the ctx', show)"
    )
}

/// One embedded round: wait for the token's reply, drain to the
/// silence, hand back the events for the emits the handler made.
/// [`link_round`]'s events-and-answer shape: the round reads from
/// one collected stream.
fn embedded_round(host: &LuaHost, token: u64) -> (Vec<HostEvent>, LinkAnswer, bool) {
    let mut events = events_until(
        host,
        |event| matches!(event, HostEvent::LinkAnswer { token: t, .. } if *t == token),
        LONG_WAIT,
    );
    events.extend(events_until_quiet(host));
    let (answer, stale) = events
        .iter()
        .find_map(|event| match event {
            HostEvent::LinkAnswer {
                token: t,
                answer,
                stale,
            } if *t == token => Some((answer.clone(), *stale)),
            _ => None,
        })
        .expect("the chain replies exactly once");
    (events, answer, stale)
}

/// A site with all three values set and no link.
fn full_site() -> MenuSite {
    MenuSite {
        selection: Some("git status".to_owned()),
        word: Some("status".to_owned()),
        cwd: Some("/home/jpt/src".to_owned()),
        link: None,
    }
}

/// One line of a collected run containing `text`, without the
/// host's prefix.
fn line_with<'a>(events: &'a [HostEvent], text: &str) -> Option<&'a str> {
    log_lines(events)
        .into_iter()
        .find_map(|line| bare(line).contains(text).then_some(bare(line)))
}

/// The log lines the events carry.
fn log_lines(events: &[HostEvent]) -> Vec<&String> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line),
            _ => None,
        })
        .collect()
}

/// Write one fixture manifest: `plugin.json` in the plugin dir the
/// same id the `script` helper builds.
fn manifest(dir: &TempDir, id: &str, json: &str) {
    let plugin_dir = dir.join(id);
    fs::create_dir_all(&plugin_dir).expect("create plugin dir");
    fs::write(plugin_dir.join("plugin.json"), json).expect("write fixture manifest");
}

fn mark(host: &LuaHost, elapsed_ms: u64) {
    host.send(HostCommand::StartupMark { elapsed_ms });
}

/// A marker file the runaway fixtures check: absent, the fixture
/// spins; present, it behaves. The interpreter cannot carry state
/// across a reload (registrations lost by design, spec assumption
/// 7), so the file is the only thing that survives to tell the
/// re-run script the runaway was already paid for. Extension-less,
/// so the scan never tries to load it.
fn marker(dir: &TempDir) -> PathBuf {
    dir.join("marker")
}

/// A menu row's pick of `name`, run in `tab` over `site`.
fn menu_press(host: &LuaHost, name: &str, tab: u32, site: MenuSite) {
    host.send(HostCommand::RunMenuCommand {
        name: name.to_owned(),
        tab,
        site,
    });
}

/// Every `HostEvent::OpenUrl` in the events, `(url, hide)` in
/// arrival order.
fn open_urls(events: &[HostEvent]) -> Vec<(String, bool)> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::OpenUrl { url, hide } => Some((url.clone(), *hide)),
            _ => None,
        })
        .collect()
}

/// The channels `events` saw opened, as `(plugin, name)`.
fn opened_channels(events: &[HostEvent]) -> Vec<(String, String)> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::OutputOpen { plugin, name, .. } => Some((plugin.clone(), name.clone())),
            _ => None,
        })
        .collect()
}

/// The lines `events` carry that mention `panel_view`, in order:
/// every line the port says about a view, rejections and quiet
/// notes alike.
fn panel_view_lines(events: &[HostEvent]) -> Vec<String> {
    the_lines(events)
        .into_iter()
        .filter(|line| line.starts_with("panel_view "))
        .collect()
}

fn press(host: &LuaHost, name: &str) {
    host.send(HostCommand::RunCommand {
        name: name.to_owned(),
        tab: 1,
    });
}

/// What the scripts printed, in order: the log lines carrying a
/// tab (`print` joins its arguments with tabs; the host's own
/// lines never carry one), without the `dropterm: plugins:` prefix.
fn prints(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter(|line| line.contains('\t'))
        .map(|line| {
            line.strip_prefix("dropterm: plugins: ")
                .unwrap_or(line)
                .to_owned()
        })
        .collect()
}

/// Every `HostEvent::RunRow` in the events, `(tab, name, args)` in
/// arrival order.
#[expect(clippy::type_complexity)]
fn row_runs(events: &[HostEvent]) -> Vec<(u32, String, Vec<(String, String)>)> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::RunRow { tab, name, args } => Some((*tab, name.clone(), args.clone())),
            _ => None,
        })
        .collect()
}

/// One ask row by hand: the tab, its raw report, and the name the
/// strip shows (its default title), with neither a folder nor a
/// profile name.
fn rows_row(tab: u32, title: &str) -> TabRowsAsk {
    TabRowsAsk {
        tab,
        title: title.to_owned(),
        name: format!("Terminal {}", tab + 1),
        cwd: None,
        profile: None,
        label: None,
    }
}

/// Run one registered script command.
fn run(host: &LuaHost, name: &str) {
    host.send(HostCommand::RunCommand {
        name: name.to_owned(),
        tab: 1,
    });
}

/// Scope `tab` to `plugins` alone: one whole-map push.
fn scope(host: &LuaHost, tab: u32, plugins: &[&str]) {
    host.send(HostCommand::SetTabScopes {
        scopes: TabScopes::from([(
            tab,
            plugins.iter().map(|plugin| (*plugin).to_owned()).collect(),
        )]),
    });
}

/// Write one fixture manifest with two rows (a string and a
/// boolean), the ctx-carry tests' common shape.
fn settings_manifest(dir: &TempDir, extra_activation: &str) {
    manifest(
        dir,
        "p",
        &format!(
            r#"{{ "commands": [ {{ "id": "show", "description": "Show" }} ],
                    "settings": [
                        {{ "key": "prefix", "type": "string", "label": "P", "default": "" }},
                        {{ "key": "enabled", "type": "boolean", "label": "E", "default": false }}
                    ]{extra_activation} }}"#
        ),
    );
}

fn sync(host: &LuaHost, prefix: &str) {
    let mut values = StoreValues::new();
    values.insert(
        "p".to_owned(),
        std::collections::BTreeMap::from([("prefix".to_owned(), serde_json::json!(prefix))]),
    );
    host.send(HostCommand::SettingsSync { values });
}

/// The log lines in one wake's events, in order, without the
/// `dropterm: plugins:` prefix.
fn the_lines(events: &[HostEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(
                line.strip_prefix("dropterm: plugins: ")
                    .unwrap_or(line)
                    .to_owned(),
            ),
            _ => None,
        })
        .collect()
}

/// The sync rows in one wake's events, the first report.
fn the_rows(events: &[HostEvent]) -> Option<Vec<PanelViewRow>> {
    events.iter().find_map(|event| match event {
        HostEvent::PanelViewsSync { views } => Some(views.clone()),
        _ => None,
    })
}

mod clickable_text;
mod clipboard_signal;
mod clipboard_verb;
mod context_menu_rows;
mod host_lifecycle;
mod jobs;
mod link_hooks;
mod link_open;
mod output_channels;
mod panel_bands;
mod panel_bands_decision_13;
mod panel_controls;
mod panel_float;
mod panel_verbs;
mod plugin_audience;
mod plugin_manifest;
mod plugin_storage;
mod progress_slot;
mod script_commands;
mod style_engine;
mod tab_rows;
mod tab_titles;

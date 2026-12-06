use super::*;
// --- the output channel's docs pins (output-channels, OC4) ---

/// The output-channels spec's first Lua example, verbatim.
const OUTPUT_EXAMPLE: &str = "\
local build = dropterm.output('build')
build:line('compile started')
build:line('compile done in 12.4s')
build:clear()";

/// The output-channels spec's handler example, verbatim: a channel
/// opened inside a command handler is that plugin's own.
const OUTPUT_HANDLER_EXAMPLE: &str = "\
dropterm.command('build', 'Run the build', function()
  local log = dropterm.output('build')
  log:line('compile started')
end)";

#[test]
fn the_docs_carry_the_output_example_verbatim() {
    assert!(
        output_section().contains(OUTPUT_EXAMPLE),
        "the output-channels spec's first Lua example must appear verbatim in the docs"
    );
}

#[test]
fn the_docs_carry_the_output_handler_example_verbatim() {
    assert!(
        output_section().contains(OUTPUT_HANDLER_EXAMPLE),
        "the output-channels spec's handler example must appear verbatim in the docs"
    );
}

/// Run a docs example's Lua as the script of a plugin named
/// `example`, and return the channel traffic it raises — `open`,
/// `line`, and `clear` rows in arrival order. The load's last
/// registry report says the top-level calls are in; `command`,
/// when given, then runs once, and its first line says its handler
/// is done.
fn output_traffic_of(example: &str, command: Option<&str>) -> Vec<String> {
    let dir = TempDir::new("docs-output-example");
    fs::create_dir_all(dir.0.join("example")).expect("the plugin dir");
    fs::write(
        dir.0.join("example").join("plugin.lua"),
        format!("dropterm = require('dropterm')\n{example}"),
    )
    .expect("the fixture writes");
    let host = LuaHost::new(&dir.0);
    let mut traffic = Vec::new();
    let wants_line = command.is_some();
    let mut loaded = false;
    let mut sent = !wants_line;
    let mut ran = false;
    // Any work item loads the script; the example's top-level
    // calls run as it loads.
    host.handle().emit(SLOT_EVENT, json!({}));
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let Some(event) = host.try_event() else {
            assert!(
                Instant::now() < deadline,
                "the example raises no more channel traffic: {example}"
            );
            if loaded && sent && (ran || !wants_line) {
                return traffic;
            }
            if loaded && !sent {
                sent = true;
                host.send(crate::core::lua_host::HostCommand::RunCommand {
                    name: command.expect("a command to run").to_owned(),
                    tab: 1,
                });
            }
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        loaded |= matches!(event, HostEvent::PanelViewsSync { .. });
        ran |= sent && matches!(event, HostEvent::OutputLine { .. });
        match event {
            HostEvent::OutputOpen { plugin, name, .. } => {
                traffic.push(format!("open {name} by {plugin}"));
            }
            HostEvent::OutputLine { name, text, .. } => {
                traffic.push(format!("line {name}: {text}"));
            }
            HostEvent::OutputClear { name, .. } => {
                traffic.push(format!("clear {name}"));
            }
            _ => {}
        }
    }
}

#[test]
fn the_docs_output_example_raises_the_traffic_it_shows() {
    assert_eq!(
        output_traffic_of(OUTPUT_EXAMPLE, None),
        vec![
            "open build by example".to_owned(),
            "line build: compile started".to_owned(),
            "line build: compile done in 12.4s".to_owned(),
            "clear build".to_owned(),
        ],
        "the docs' first example must open the channel, write both lines, and clear it"
    );
}

#[test]
fn the_docs_output_handler_example_opens_its_channel_from_the_handler() {
    assert_eq!(
        output_traffic_of(OUTPUT_HANDLER_EXAMPLE, Some("build")),
        vec![
            "open build by example".to_owned(),
            "line build: compile started".to_owned(),
        ],
        "the docs' handler example must open the channel under its own plugin and write its line"
    );
}

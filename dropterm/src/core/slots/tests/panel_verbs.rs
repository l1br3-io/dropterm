use super::*;
// --- the Panel calls' docs pins (panel-verbs, PV4) ---

/// The Panel calls' example, verbatim: a command that floats the
/// Panel `dev` where the plugin first wants it.
const PANEL_CALLS_DOC_EXAMPLE: &str = "\
local dropterm = require('dropterm')

-- A command that shows the plugin's panel where the plugin first wants it.
dropterm.command('show-build', 'Show the build panel', function()
  dropterm.panels.float('dev', { x = 40, y = 48, width = 560, height = 320 })
end)";

#[test]
fn the_docs_carry_the_panel_calls_example_verbatim() {
    assert!(
        panel_views_section().contains(PANEL_CALLS_DOC_EXAMPLE),
        "the Panel calls' Lua example must appear verbatim in the docs"
    );
}

/// Run the Panel calls example as the script of a plugin whose
/// manifest declares the Panel `dev`, press its command once, and
/// return the calls that rode, as `(call, panel, suggestion)`.
fn panel_calls_example_traffic() -> Vec<(
    crate::core::lua_host::PanelCall,
    String,
    Option<crate::core::lua_host::PanelSuggestion>,
)> {
    let dir = TempDir::new("docs-panel-calls-example");
    fs::create_dir_all(dir.0.join("example")).expect("the plugin dir");
    fs::write(
        dir.0.join("example").join("plugin.json"),
        r#"{ "activation": ["on_startup"], "panels": [{ "id": "dev", "title": "Dev" }] }"#,
    )
    .expect("the fixture writes");
    fs::write(
        dir.0.join("example").join("plugin.lua"),
        PANEL_CALLS_DOC_EXAMPLE,
    )
    .expect("the fixture writes");
    let host = LuaHost::new(&dir.0);
    let mut calls = Vec::new();
    let mut loaded = false;
    let mut pressed = false;
    // Any work item loads the script; the command presses once
    // the registry's report says its registration is in.
    host.handle().emit(SLOT_EVENT, json!({}));
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let Some(event) = host.try_event() else {
            assert!(
                Instant::now() < deadline,
                "the example raises no more traffic"
            );
            if loaded {
                if pressed {
                    return calls;
                }
                pressed = true;
                host.send(crate::core::lua_host::HostCommand::RunCommand {
                    name: "show-build".to_owned(),
                    tab: 1,
                });
            }
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        loaded |= matches!(event, HostEvent::CommandsSync { .. });
        if let HostEvent::PanelVerb {
            call,
            panel,
            bounds,
        } = event
        {
            calls.push((call, panel, bounds));
        }
    }
}

#[test]
fn the_docs_panel_calls_example_floats_its_panel_at_its_suggestion() {
    assert_eq!(
        panel_calls_example_traffic(),
        vec![(
            crate::core::lua_host::PanelCall::Float,
            "dev".to_owned(),
            Some(crate::core::lua_host::PanelSuggestion {
                x: 40.,
                y: 48.,
                w: 560.,
                h: 320.,
            }),
        )],
        "the example's command must float the Panel it names, at the place it suggests"
    );
}

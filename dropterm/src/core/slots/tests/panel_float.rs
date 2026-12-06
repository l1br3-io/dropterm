use super::*;
// --- the Panels' docs pins (panel-float, PF9) ---

/// The Panels section's Lua example, verbatim: a view naming a
/// Panel and a channel naming one.
const PANELS_DOC_EXAMPLE: &str = "\
dropterm.panel_view('tasks', {
  container = 'right-rail',
  title = 'Tasks',
  panel = 'review',
}, function(ctx)
  return { kind = 'panel', rows = { { text = 'ship the spec review' } } }
end)
local log = dropterm.output('review-log', { panel = 'review' })
log:line('review opened')";

#[test]
fn the_docs_carry_the_panels_example_verbatim() {
    assert!(
        panels_section().contains(PANELS_DOC_EXAMPLE),
        "the Panels section's Lua example must appear verbatim in the docs"
    );
}

/// Run the Panels example's Lua as the script of a plugin named
/// `example`, and return what it raises, in arrival order: each
/// channel open as `open <name> in <panel>`, each line, and the
/// registry report's rows as `view <id> in <panel>`.
fn panels_example_traffic() -> Vec<String> {
    let dir = TempDir::new("docs-panels-example");
    fs::create_dir_all(dir.0.join("example")).expect("the plugin dir");
    fs::write(
        dir.0.join("example").join("plugin.lua"),
        format!("dropterm = require('dropterm')\n{PANELS_DOC_EXAMPLE}"),
    )
    .expect("the fixture writes");
    let host = LuaHost::new(&dir.0);
    let mut traffic = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    // Any work item loads the script; the example's calls run as
    // it loads, and the report closes the load.
    host.handle().emit(SLOT_EVENT, json!({}));
    loop {
        let Some(event) = host.try_event() else {
            assert!(
                Instant::now() < deadline,
                "the example raises no more traffic"
            );
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        let reported = match event {
            HostEvent::OutputOpen {
                plugin,
                name,
                panel,
            } => {
                traffic.push(format!(
                    "open {name} in {} by {plugin}",
                    panel.as_deref().unwrap_or("no panel")
                ));
                false
            }
            HostEvent::OutputLine { name, text, .. } => {
                traffic.push(format!("line {name}: {text}"));
                false
            }
            HostEvent::PanelViewsSync { views } => {
                for view in views {
                    traffic.push(format!(
                        "view {} in {}",
                        view.id,
                        view.panel.as_deref().unwrap_or("no panel")
                    ));
                }
                true
            }
            _ => false,
        };
        if reported {
            return traffic;
        }
    }
}

#[test]
fn the_docs_panels_example_names_its_panel_as_it_shows() {
    assert_eq!(
        panels_example_traffic(),
        vec![
            "open review-log in review by example".to_owned(),
            "line review-log: review opened".to_owned(),
            "view tasks in review".to_owned(),
        ],
        "the example's view and channel both join the Panel it names"
    );
}

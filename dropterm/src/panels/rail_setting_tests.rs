use super::*;

fn view(id: &str, title: &str) -> PanelViewRow {
    PanelViewRow {
        id: id.to_owned(),
        title: title.to_owned(),
        container: dropterm::core::lua_host::RIGHT_RAIL.to_owned(),
        panel: None,
        plugin: None,
    }
}

/// A store holding one channel per (plugin, name), opened in
/// order.
fn channels(seats: &[(&str, &str)]) -> OutputChannels {
    let mut store = OutputChannels::default();
    for (plugin, name) in seats {
        store.open(plugin, name, None);
    }
    store
}

/// The user's list, set.
fn list(entries: &[&str]) -> Vec<String> {
    entries.iter().map(|entry| (*entry).to_owned()).collect()
}

/// The rows as (address, label, ticked, loaded).
fn shape(rows: &[RailSettingRow]) -> Vec<(&str, &str, bool, bool)> {
    rows.iter()
        .map(|row| {
            (
                row.address.as_str(),
                row.label.as_str(),
                row.ticked,
                row.loaded,
            )
        })
        .collect()
}

/// Unset is today: the registry's views in registration order,
/// then the channels in creation order, every row ticked and
/// loaded.
#[test]
fn an_unset_list_gives_todays_order_with_every_row_ticked() {
    let views = [view("tasks", "Tasks"), view("git", "Git")];
    let store = channels(&[("ops", "build"), ("ops", "test")]);
    let rows = rail_setting_rows(None, &views, store.sections());
    assert_eq!(
        shape(&rows),
        [
            ("tasks", "Tasks", true, true),
            ("git", "Git", true, true),
            ("ops/build", "build", true, true),
            ("ops/test", "test", true, true),
        ]
    );
}

/// Set means the list: each listed entry in its place, a listed id
/// nothing stands behind ticked and not loaded, then the standing
/// sections the list leaves out, unticked, in the rail's own
/// order.
#[test]
fn a_set_list_keeps_its_order_with_a_not_loaded_row_in_its_place() {
    let views = [view("tasks", "Tasks"), view("git", "Git")];
    let store = channels(&[("ops", "build"), ("ops", "test")]);
    let list = list(&["ghost/panel", "git", "ops/build"]);
    let rows = rail_setting_rows(Some(&list), &views, store.sections());
    assert_eq!(
        shape(&rows),
        [
            ("ghost/panel", "ghost/panel", true, false),
            ("git", "Git", true, true),
            ("ops/build", "build", true, true),
            ("tasks", "Tasks", false, true),
            ("ops/test", "test", false, true),
        ]
    );
}

/// A repeated entry keeps its first place, as one row.
#[test]
fn a_repeated_entry_is_one_row() {
    let views = [view("tasks", "Tasks"), view("git", "Git")];
    let store = OutputChannels::default();
    let list = list(&["git", "tasks", "git"]);
    let rows = rail_setting_rows(Some(&list), &views, store.sections());
    assert_eq!(
        shape(&rows),
        [("git", "Git", true, true), ("tasks", "Tasks", true, true)]
    );
}

/// An empty list hides every standing section: each is an unticked
/// row in the rail's own order, so the page can tick it again.
#[test]
fn an_empty_list_leaves_every_standing_section_unticked() {
    let views = [view("tasks", "Tasks")];
    let store = channels(&[("ops", "build")]);
    let rows = rail_setting_rows(Some(&[]), &views, store.sections());
    assert_eq!(
        shape(&rows),
        [
            ("tasks", "Tasks", false, true),
            ("ops/build", "build", false, true),
        ]
    );
}

/// A slashed id reads as the resolver reads it: the channel's
/// address while that channel stands, otherwise the view's own id.
#[test]
fn a_view_id_carrying_a_slash_reads_as_the_resolver_reads_it() {
    let views = [view("ops/build", "Build view")];
    let list = list(&["ops/build"]);

    // No channel stands behind the address: the entry is the
    // view's own id.
    let store = OutputChannels::default();
    let rows = rail_setting_rows(Some(&list), &views, store.sections());
    assert_eq!(shape(&rows), [("ops/build", "Build view", true, true)]);

    // The channel stands: the entry names it, and the view is the
    // unticked row after it.
    let store = channels(&[("ops", "build")]);
    let rows = rail_setting_rows(Some(&list), &views, store.sections());
    assert_eq!(
        shape(&rows),
        [
            ("ops/build", "build", true, true),
            ("ops/build", "Build view", false, true),
        ]
    );
}

/// The unticked rows are the resolver's own `hidden` list, in its
/// order: the page decides nothing for itself about what the list
/// leaves out.
#[test]
fn the_unticked_rows_are_the_resolver_s_hidden_list() {
    let views = [view("tasks", "Tasks"), view("git", "Git")];
    let store = channels(&[("ops", "build"), ("ops", "test")]);
    for entries in [
        list(&[]),
        list(&["git"]),
        list(&["ops/test", "ghost", "tasks"]),
    ] {
        let order = order_rail_sections(&views, store.sections(), Some(&entries));
        let rows = rail_setting_rows(Some(&entries), &views, store.sections());
        let unticked: Vec<&str> = rows
            .iter()
            .filter(|row| !row.ticked)
            .map(|row| row.address.as_str())
            .collect();
        assert_eq!(unticked, order.hidden, "the list {entries:?}");
    }
}

// --- the planners (rail-settings RT4) ---

/// The fixture the planner pins stand on: the views `tasks` and
/// `git`, the channels `ops/build` and `ops/test`, read through the
/// user's `list`.
fn rows_for(list: Option<&[String]>) -> Vec<RailSettingRow> {
    let views = [view("tasks", "Tasks"), view("git", "Git")];
    let mut store = OutputChannels::default();
    store.open("ops", "build", None);
    store.open("ops", "test", None);
    rail_setting_rows(list, &views, store.sections())
}

/// The list a plan writes, or `None`.
fn written(plan: Option<&[String]>) -> Option<Vec<&str>> {
    plan.map(|entries| entries.iter().map(String::as_str).collect())
}

/// A view seated on the left rail (left-rail spec): the left
/// list's rows are the left rail's alone, with no channel.
fn left_view(id: &str, title: &str) -> PanelViewRow {
    PanelViewRow {
        container: dropterm::core::lua_host::LEFT_RAIL.to_owned(),
        ..view(id, title)
    }
}

/// Nothing is written before a press, so the first untick with the
/// list unset writes the whole standing list, without the row.
#[test]
fn the_first_untick_on_an_unset_list_writes_the_standing_list_without_the_row() {
    let rows = rows_for(None);
    assert_eq!(
        written(plan_rail_section_toggle(&rows, "git", false).as_deref()),
        Some(vec!["tasks", "ops/build", "ops/test"])
    );
}

/// The left list goes through the same builder and planners as the
/// right's (left-rail spec), with no channel: the first untick on
/// an unset left list writes the standing left list without the
/// row.
#[test]
fn the_first_untick_on_an_unset_left_list_writes_the_standing_left_list_without_the_row() {
    let views = [left_view("notes", "Notes"), left_view("scratch", "Scratch")];
    let rows = rail_setting_rows(None, &views, std::iter::empty());
    assert_eq!(
        written(plan_rail_section_toggle(&rows, "notes", false).as_deref()),
        Some(vec!["scratch"]),
        "the other left view, alone"
    );
}

/// A ticked-again left view joins the left list at its end: the
/// page keeps no place for an unticked row.
#[test]
fn a_ticked_again_left_view_joins_the_left_list_at_its_end() {
    let views = [left_view("notes", "Notes"), left_view("scratch", "Scratch")];
    let list = list(&["notes"]);
    let rows = rail_setting_rows(Some(&list), &views, std::iter::empty());
    assert_eq!(
        written(plan_rail_section_toggle(&rows, "scratch", true).as_deref()),
        Some(vec!["notes", "scratch"]),
        "after the listed view"
    );
}

/// A right view's id in the left list is a not-loaded row: the
/// left rows are the left rail's alone, so nothing stands behind
/// it there.
#[test]
fn a_right_view_s_id_in_the_left_list_is_a_not_loaded_row() {
    let views = [left_view("notes", "Notes")];
    let list = list(&["tasks"]);
    let rows = rail_setting_rows(Some(&list), &views, std::iter::empty());
    assert_eq!(
        shape(&rows),
        [
            ("tasks", "tasks", true, false),
            ("notes", "Notes", false, true),
        ],
        "the right view's id not loaded, then the left view unlisted"
    );
}

/// The first move with the list unset writes today's order with the
/// swap.
#[test]
fn the_first_move_on_an_unset_list_writes_todays_order_with_the_swap() {
    let rows = rows_for(None);
    assert_eq!(
        written(plan_rail_section_move(&rows, "git", ReorderDirection::Up).as_deref()),
        Some(vec!["git", "tasks", "ops/build", "ops/test"])
    );
}

/// A move trades a ticked row with its neighbor in the list, and
/// leaves the unticked rows out of what it writes.
#[test]
fn a_move_trades_a_ticked_row_with_its_neighbor_in_the_list() {
    let list = list(&["ops/build", "git", "tasks"]);
    let rows = rows_for(Some(&list));
    assert_eq!(
        written(plan_rail_section_move(&rows, "git", ReorderDirection::Up).as_deref()),
        Some(vec!["git", "ops/build", "tasks"])
    );
    assert_eq!(
        written(plan_rail_section_move(&rows, "git", ReorderDirection::Down).as_deref()),
        Some(vec!["ops/build", "tasks", "git"])
    );
}

/// A tick appends the row: the page keeps no place for an unticked
/// row, so the row returns at the end of the list.
#[test]
fn a_tick_appends_the_row_to_the_list() {
    let list = list(&["git"]);
    let rows = rows_for(Some(&list));
    assert_eq!(
        written(plan_rail_section_toggle(&rows, "ops/build", true).as_deref()),
        Some(vec!["git", "ops/build"])
    );
}

/// An untick of a not-loaded row removes its entry: the row is how
/// the user drops an id nothing stands behind.
#[test]
fn an_untick_of_a_not_loaded_row_removes_it() {
    let list = list(&["ghost/panel", "git"]);
    let rows = rows_for(Some(&list));
    assert_eq!(
        written(plan_rail_section_toggle(&rows, "ghost/panel", false).as_deref()),
        Some(vec!["git"])
    );
}

/// A press asking for the row's standing state plans nothing: never
/// a same-value write.
#[test]
fn a_press_asking_for_the_row_s_standing_state_plans_nothing() {
    let list = list(&["git"]);
    let rows = rows_for(Some(&list));
    assert_eq!(
        plan_rail_section_toggle(&rows, "git", true),
        None,
        "ticking a ticked row"
    );
    assert_eq!(
        plan_rail_section_toggle(&rows, "tasks", false),
        None,
        "unticking an unticked row"
    );
}

/// A press on a row whose section left between the render and the
/// click plans nothing, whatever it asks.
#[test]
fn a_press_on_an_address_no_row_carries_plans_nothing() {
    let rows = rows_for(None);
    assert_eq!(plan_rail_section_toggle(&rows, "gone", true), None);
    assert_eq!(plan_rail_section_toggle(&rows, "gone", false), None);
    assert_eq!(
        plan_rail_section_move(&rows, "gone", ReorderDirection::Up),
        None
    );
}

/// An unticked row has no place in the list, so its move plans
/// nothing.
#[test]
fn an_unticked_row_s_move_plans_nothing() {
    let list = list(&["git"]);
    let rows = rows_for(Some(&list));
    assert_eq!(
        plan_rail_section_move(&rows, "tasks", ReorderDirection::Up),
        None
    );
    assert_eq!(
        plan_rail_section_move(&rows, "tasks", ReorderDirection::Down),
        None
    );
}

/// A boundary press plans nothing: the first row has no row above
/// it, the last none below.
#[test]
fn a_boundary_press_plans_nothing() {
    let rows = rows_for(None);
    assert_eq!(
        plan_rail_section_move(&rows, "tasks", ReorderDirection::Up),
        None
    );
    assert_eq!(
        plan_rail_section_move(&rows, "ops/test", ReorderDirection::Down),
        None
    );
}

/// Unticking the last standing row gives the empty list: the rail
/// stands and shows no section.
#[test]
fn unticking_every_row_gives_the_empty_list() {
    let rows = [RailSettingRow {
        address: "tasks".to_owned(),
        label: "Tasks".to_owned(),
        ticked: true,
        loaded: true,
    }];
    assert_eq!(
        written(plan_rail_section_toggle(&rows, "tasks", false).as_deref()),
        Some(vec![])
    );
}

/// The disabled rule: Up and Down would write nothing on an
/// unticked row and at the list's ends.
#[test]
fn up_and_down_are_disabled_on_an_unticked_row_and_at_the_ends() {
    let rows = rows_for(None);
    for (address, direction, can) in [
        ("tasks", ReorderDirection::Up, false),
        ("tasks", ReorderDirection::Down, true),
        ("git", ReorderDirection::Up, true),
        ("git", ReorderDirection::Down, true),
        ("ops/test", ReorderDirection::Up, true),
        ("ops/test", ReorderDirection::Down, false),
    ] {
        assert_eq!(
            rail_row_can_move(&rows, address, direction),
            can,
            "{address} {direction:?}"
        );
    }
    let list = list(&["git"]);
    let rows = rows_for(Some(&list));
    assert!(
        !rail_row_can_move(&rows, "tasks", ReorderDirection::Down),
        "an unticked row"
    );
}

/// A tick whose address already stands in the list through another
/// row plans nothing: the rail could show nothing more, and a write
/// would only append a repeat.
#[test]
fn a_tick_whose_address_already_stands_in_the_list_plans_nothing() {
    let views = [view("ops/build", "Build view")];
    let mut store = OutputChannels::default();
    store.open("ops", "build", None);
    let list = list(&["ops/build"]);
    let rows = rail_setting_rows(Some(&list), &views, store.sections());
    assert_eq!(
        rows.iter().map(|row| row.ticked).collect::<Vec<_>>(),
        [true, false],
        "the channel is listed; the view is its unticked twin"
    );
    assert_eq!(plan_rail_section_toggle(&rows, "ops/build", true), None);
}

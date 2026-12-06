use super::*;

fn view(id: &str) -> PanelViewRow {
    PanelViewRow {
        id: id.to_owned(),
        title: id.to_owned(),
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

/// The addresses a resolved order lays, in order.
fn addresses(order: &RailOrder<'_>) -> Vec<String> {
    order.sections.iter().map(RailSectionRef::address).collect()
}

/// Unset is today: every registry view in registration order,
/// then every channel in creation order, and no gap to name.
#[test]
fn an_unset_list_lays_the_views_then_the_channels_in_their_own_orders() {
    let views = [view("tasks"), view("git")];
    let store = channels(&[("ops", "test"), ("ops", "build")]);
    let order = order_rail_sections(&views, store.sections(), None);
    assert_eq!(addresses(&order), ["tasks", "git", "ops/test", "ops/build"]);
    assert!(
        order.absent.is_empty() && order.repeated.is_empty() && order.hidden.is_empty(),
        "an unset list names no gap: {order:?}"
    );
}

/// Set means exactly the list: each listed entry that stands lays
/// once, in list order, with the two kinds interleaved as listed.
#[test]
fn a_set_list_lays_exactly_the_standing_listed_sections_in_list_order() {
    let views = [view("tasks"), view("git")];
    let store = channels(&[("ops", "build"), ("ops", "test")]);
    let order = order_rail_sections(
        &views,
        store.sections(),
        Some(&list(&["ops/build", "git", "tasks"])),
    );
    assert_eq!(
        order.sections,
        [
            RailSectionRef::Channel {
                plugin: "ops",
                name: "build",
            },
            RailSectionRef::View("git"),
            RailSectionRef::View("tasks"),
        ],
        "the list's order, a channel above a view"
    );
    assert!(
        order.absent.is_empty() && order.repeated.is_empty(),
        "every entry stands once: {order:?}"
    );
    assert_eq!(
        order.hidden,
        ["ops/test"],
        "the channel the list leaves out is hidden"
    );
}

/// A listed id nothing stands behind lays nothing and is
/// reported: a view id no plugin registered, a channel address
/// nothing opened, and an id that is neither.
#[test]
fn a_listed_id_nothing_stands_behind_is_reported_and_lays_nothing() {
    let views = [view("tasks")];
    let store = channels(&[("ops", "build")]);
    let order = order_rail_sections(
        &views,
        store.sections(),
        Some(&list(&[
            "ghost",
            "tasks",
            "ops/deploy",
            "nobody/build",
            "a/b/c",
        ])),
    );
    assert_eq!(
        order.sections,
        [RailSectionRef::View("tasks")],
        "the one standing entry lays alone"
    );
    assert_eq!(
        order.absent,
        ["ghost", "ops/deploy", "nobody/build", "a/b/c"],
        "each absent id once, in list order"
    );
    assert!(order.repeated.is_empty());
    assert_eq!(
        order.hidden,
        ["ops/build"],
        "the channel the list leaves out is hidden, as in any set list"
    );
}

/// A repeated entry keeps its first place and is named once; an
/// absent id is absent once and never also a repeat.
#[test]
fn a_repeated_entry_keeps_its_first_place_and_is_reported_once() {
    let views = [view("tasks"), view("git")];
    let store = channels(&[("ops", "build")]);
    let order = order_rail_sections(
        &views,
        store.sections(),
        Some(&list(&[
            "git",
            "ops/build",
            "tasks",
            "git",
            "ops/build",
            "git",
        ])),
    );
    assert_eq!(
        addresses(&order),
        ["git", "ops/build", "tasks"],
        "each entry once, at its first place"
    );
    assert_eq!(
        order.repeated,
        ["git", "ops/build"],
        "each repeated entry named once, in list order"
    );
    assert!(order.absent.is_empty());
    assert!(order.hidden.is_empty());

    let order = order_rail_sections(
        &views,
        store.sections(),
        Some(&list(&["ghost", "tasks", "ghost"])),
    );
    assert_eq!(order.absent, ["ghost"], "an absent id is absent once");
    assert!(
        order.repeated.is_empty(),
        "and never also a repeat: an id sits in one gap list alone"
    );
}

/// An empty list lays nothing and names every standing section:
/// the rail stands and shows none of them.
#[test]
fn an_empty_list_lays_nothing_and_names_every_standing_section() {
    let views = [view("tasks")];
    let store = channels(&[("ops", "build"), ("ops", "test")]);
    let order = order_rail_sections(&views, store.sections(), Some(&[]));
    assert!(order.sections.is_empty());
    assert!(order.absent.is_empty() && order.repeated.is_empty());
    assert_eq!(
        order.hidden,
        ["tasks", "ops/build", "ops/test"],
        "every standing section, in the rail's own order"
    );
}

/// A slashed entry is the channel's address only while that
/// channel stands; otherwise it is a view id, matched exactly.
#[test]
fn a_slashed_entry_is_the_standing_channel_and_otherwise_a_view_id() {
    let views = [view("ops/build")];
    // No channel stands behind the address: the entry is the
    // view's own id.
    let store = OutputChannels::default();
    let order = order_rail_sections(&views, store.sections(), Some(&list(&["ops/build"])));
    assert_eq!(order.sections, [RailSectionRef::View("ops/build")]);
    assert!(order.hidden.is_empty(), "the view is listed");

    // The collision: the channel stands, the entry names it, and
    // the view is hidden and named.
    let store = channels(&[("ops", "build")]);
    let order = order_rail_sections(&views, store.sections(), Some(&list(&["ops/build"])));
    assert_eq!(
        order.sections,
        [RailSectionRef::Channel {
            plugin: "ops",
            name: "build",
        }],
        "the channel wins the address"
    );
    assert_eq!(order.hidden, ["ops/build"], "the view is hidden and named");

    // Two slashes are never a channel address, whatever stands:
    // the entry is a view id.
    let views = [view("a/b/c")];
    let store = channels(&[("a", "b/c")]);
    let order = order_rail_sections(&views, store.sections(), Some(&list(&["a/b/c"])));
    assert_eq!(
        order.sections,
        [RailSectionRef::View("a/b/c")],
        "the view takes an entry that is not a channel address"
    );
}

/// A standing section the list leaves out is hidden and named, in
/// the rail's own order; an unset list hides nothing.
#[test]
fn a_standing_section_the_list_leaves_out_is_hidden_and_named() {
    let views = [view("tasks"), view("git"), view("notes")];
    let store = channels(&[("ops", "build"), ("ops", "test")]);
    let order = order_rail_sections(&views, store.sections(), Some(&list(&["git", "ops/test"])));
    assert_eq!(
        addresses(&order),
        ["git", "ops/test"],
        "the listed two lay alone"
    );
    assert_eq!(
        order.hidden,
        ["tasks", "notes", "ops/build"],
        "the unlisted views in registration order, then the unlisted channels in creation order"
    );

    let order = order_rail_sections(&views, store.sections(), None);
    assert!(order.hidden.is_empty(), "an unset list hides nothing");
}

// --- the two gap lines' memo (rail-sections, RS3) ---

/// A memo past the registry's first report.
fn reported() -> RailSectionNotices {
    let mut notices = RailSectionNotices::default();
    notices.note_registry_report();
    notices
}

/// No line before the registry's first report: the tick loop
/// starts before the plugin host has loaded, and every launch with
/// a set list would otherwise name each listed section for a beat.
#[test]
fn nothing_is_said_before_the_registry_reports() {
    let mut notices = RailSectionNotices::default();
    let views = [view("tasks")];
    let store = channels(&[("ops", "build")]);
    let gapped = order_rail_sections(&views, store.sections(), Some(&list(&["ghost"])));
    assert!(
        notices.note(&gapped).is_empty(),
        "no line before the registry's first report"
    );
    notices.note_registry_report();
    assert_eq!(
        notices.note(&gapped),
        [
            "dropterm: plugins: rail sections configured but not standing: [\"ghost\"]",
            "dropterm: plugins: rail sections standing but not listed: [\"tasks\", \"ops/build\"]",
        ],
        "the same order speaks once the registry has reported, not standing first"
    );
}

/// A line is said when its list changes and never when it empties:
/// the emptied list is stored, so the same gap is news when it
/// returns.
#[test]
fn a_line_is_said_when_its_list_changes_and_never_when_it_empties() {
    let mut notices = reported();
    let views = [view("tasks")];
    let store = channels(&[("ops", "build")]);
    // Every list here names the channel, so the hidden set stays
    // empty and the not standing list is the only news.
    let one_ghost = order_rail_sections(
        &views,
        store.sections(),
        Some(&list(&["ghost", "tasks", "ops/build"])),
    );
    assert_eq!(
        notices.note(&one_ghost),
        ["dropterm: plugins: rail sections configured but not standing: [\"ghost\"]"],
        "said once"
    );
    assert!(
        notices.note(&one_ghost).is_empty(),
        "the same list is quiet"
    );
    // The repeat stands, so its later copy joins the line after
    // the absent address; an absent id is never also a repeat.
    let repeated = order_rail_sections(
        &views,
        store.sections(),
        Some(&list(&["ghost", "tasks", "tasks", "ops/build"])),
    );
    assert_eq!(
        notices.note(&repeated),
        ["dropterm: plugins: rail sections configured but not standing: [\"ghost\", \"tasks\"]"],
        "a changed list is said with its new content: the absent address, then the repeat"
    );
    let whole = order_rail_sections(
        &views,
        store.sections(),
        Some(&list(&["tasks", "ops/build"])),
    );
    assert!(
        notices.note(&whole).is_empty(),
        "a list that empties is stored and never said"
    );
    assert_eq!(
        notices.note(&repeated),
        ["dropterm: plugins: rail sections configured but not standing: [\"ghost\", \"tasks\"]"],
        "and the gap returning is news again, which proves the emptied list was stored"
    );
}

/// A memo names its rail in both its lines (left-rail spec): the
/// left rail's memo says `left rail sections`, and the right's,
/// the default, says `rail sections`, the wording RS3 froze.
#[test]
fn a_memo_names_its_rail_in_its_two_lines() {
    let views = [view("notes")];
    let gapped = order_rail_sections(&views, std::iter::empty(), Some(&list(&["ghost"])));
    let mut left = RailSectionNotices::for_seat(dropterm::core::lua_host::PanelSeat::LeftRail);
    left.note_registry_report();
    assert_eq!(
        left.note(&gapped),
        [
            "dropterm: plugins: left rail sections configured but not standing: [\"ghost\"]",
            "dropterm: plugins: left rail sections standing but not listed: [\"notes\"]",
        ],
        "the left rail's wording"
    );
    let mut right = RailSectionNotices::for_seat(dropterm::core::lua_host::PanelSeat::RightRail);
    right.note_registry_report();
    assert_eq!(
        right.note(&gapped),
        [
            "dropterm: plugins: rail sections configured but not standing: [\"ghost\"]",
            "dropterm: plugins: rail sections standing but not listed: [\"notes\"]",
        ],
        "the right rail's wording, the default's"
    );
}

/// The same hidden set is quiet from the second evaluation on, and
/// an unset list, which empties both gaps without a line, lets the
/// same set speak again.
#[test]
fn the_same_list_is_quiet_and_an_unset_list_lets_it_speak_again() {
    let mut notices = reported();
    let views = [view("tasks"), view("git")];
    let store = channels(&[("ops", "build")]);
    let tasks_alone = order_rail_sections(&views, store.sections(), Some(&list(&["tasks"])));
    let line = "dropterm: plugins: rail sections standing but not listed: [\"git\", \"ops/build\"]";
    assert_eq!(
        notices.note(&tasks_alone),
        [line],
        "the hidden set is said once"
    );
    assert!(
        notices.note(&tasks_alone).is_empty(),
        "the same list is quiet"
    );
    let unset = order_rail_sections(&views, store.sections(), None);
    assert!(
        notices.note(&unset).is_empty(),
        "an unset list empties the gaps without a line"
    );
    assert_eq!(
        notices.note(&tasks_alone),
        [line],
        "the same gap speaks again once the list returns"
    );
}

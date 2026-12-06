use super::*;

/// The seats in creation order, each as (plugin, name).
fn seats(store: &OutputChannels) -> Vec<(String, String)> {
    store
        .sections()
        .map(|section| (section.plugin.to_owned(), section.name.to_owned()))
        .collect()
}

/// One channel's lines, oldest first — `None` when no such
/// channel stands.
fn lines(store: &OutputChannels, plugin: &str, name: &str) -> Option<Vec<String>> {
    store
        .sections()
        .find(|section| section.plugin == plugin && section.name == name)
        .map(|section| section.lines.to_vec())
}

/// A channel opened is one seat; opened again it is the same
/// seat, and only the first open says it created one.
#[test]
fn opening_twice_is_one_seat_and_only_the_first_open_creates_it() {
    let mut store = OutputChannels::default();
    assert!(seats(&store).is_empty(), "a fresh store holds no seat");
    assert!(
        store.open("toolkit", "build", None),
        "the first open creates the seat"
    );
    assert!(
        !store.open("toolkit", "build", None),
        "the second open finds the seat standing"
    );
    assert_eq!(
        seats(&store),
        vec![("toolkit".to_owned(), "build".to_owned())],
        "one seat, empty until its first line"
    );
    assert_eq!(
        lines(&store, "toolkit", "build"),
        Some(Vec::new()),
        "the section exists from creation, with no line"
    );
}

/// A channel is scoped to its plugin: two plugins may both open
/// `build` and hold two channels apart.
#[test]
fn two_plugins_hold_the_same_named_channel_apart() {
    let mut store = OutputChannels::default();
    store.open("a", "build", None);
    store.open("b", "build", None);
    store.line("a", "build", "a's line".to_owned());
    store.line("b", "build", "b's line".to_owned());
    assert_eq!(
        seats(&store),
        vec![
            ("a".to_owned(), "build".to_owned()),
            ("b".to_owned(), "build".to_owned())
        ]
    );
    assert_eq!(
        lines(&store, "a", "build"),
        Some(vec!["a's line".to_owned()]),
        "a's line never reaches b's channel"
    );
    assert_eq!(
        lines(&store, "b", "build"),
        Some(vec!["b's line".to_owned()])
    );
}

/// Lines append in call order.
#[test]
fn lines_append_in_call_order() {
    let mut store = OutputChannels::default();
    store.open("toolkit", "build", None);
    store.line("toolkit", "build", "compile started".to_owned());
    store.line("toolkit", "build", "compile done in 12.4s".to_owned());
    store.line("toolkit", "build", "42".to_owned());
    assert_eq!(
        lines(&store, "toolkit", "build"),
        Some(vec![
            "compile started".to_owned(),
            "compile done in 12.4s".to_owned(),
            "42".to_owned()
        ])
    );
}

/// The ring: a channel keeps its newest 200 lines, the oldest
/// leaving first.
#[test]
fn the_201st_line_evicts_the_oldest() {
    let mut store = OutputChannels::default();
    store.open("toolkit", "build", None);
    for number in 1..=201 {
        store.line("toolkit", "build", number.to_string());
    }
    let kept = lines(&store, "toolkit", "build").expect("the channel stands");
    assert_eq!(kept.len(), MAX_CHANNEL_LINES, "the ring holds its bound");
    assert_eq!(kept[0], "2", "the first line left");
    assert_eq!(kept[MAX_CHANNEL_LINES - 1], "201", "the newest stays");
    store.line("toolkit", "build", "202".to_owned());
    let kept = lines(&store, "toolkit", "build").expect("the channel stands");
    assert_eq!(kept.len(), MAX_CHANNEL_LINES);
    assert_eq!(kept[0], "3", "the ring keeps turning");
    assert_eq!(kept[MAX_CHANNEL_LINES - 1], "202");
}

/// `clear` empties the channel; the seat stands and takes lines
/// again.
#[test]
fn clear_empties_the_channel_and_the_seat_stands() {
    let mut store = OutputChannels::default();
    store.open("toolkit", "build", None);
    store.line("toolkit", "build", "first".to_owned());
    store.clear("toolkit", "build");
    assert_eq!(
        seats(&store),
        vec![("toolkit".to_owned(), "build".to_owned())],
        "clear is not a close"
    );
    assert_eq!(lines(&store, "toolkit", "build"), Some(Vec::new()));
    store.line("toolkit", "build", "after the clear".to_owned());
    assert_eq!(
        lines(&store, "toolkit", "build"),
        Some(vec!["after the clear".to_owned()]),
        "the channel writes on after a clear"
    );
}

/// A line or a clear for a channel that was never opened changes
/// nothing: no seat, no line.
#[test]
fn a_line_or_clear_for_an_unopened_channel_changes_nothing() {
    let mut store = OutputChannels::default();
    store.line("toolkit", "build", "orphan".to_owned());
    store.clear("toolkit", "build");
    assert!(
        seats(&store).is_empty(),
        "no seat is created by a line: {:?}",
        seats(&store)
    );
}

/// The sweep drops only the channels whose plugin is gone, keeps
/// the survivors' lines and order, and says how many left.
#[test]
fn the_sweep_drops_only_the_gone_plugins_channels() {
    let mut store = OutputChannels::default();
    for (plugin, name) in [
        ("a", "build"),
        ("b", "build"),
        ("a", "deploy"),
        ("c", "test"),
    ] {
        store.open(plugin, name, None);
        store.line(plugin, name, format!("{name}, by {plugin}"));
    }
    assert_eq!(store.sweep(["b", "c"]), 2, "a's two channels left");
    assert_eq!(
        seats(&store),
        vec![
            ("b".to_owned(), "build".to_owned()),
            ("c".to_owned(), "test".to_owned())
        ],
        "the survivors keep their seats and their creation order"
    );
    assert_eq!(
        lines(&store, "b", "build"),
        Some(vec!["build, by b".to_owned()]),
        "a survivor keeps its lines"
    );
    assert_eq!(
        store.sweep(["b", "c"]),
        0,
        "a sweep with nothing to drop is quiet"
    );
    assert_eq!(store.sweep([]), 2, "an empty scan sweeps everything");
}

/// A channel the sweep removed is not resurrected by a line or a
/// clear that arrives late from the old interpreter.
#[test]
fn a_swept_channel_is_not_resurrected_by_a_late_line() {
    let mut store = OutputChannels::default();
    store.open("toolkit", "build", None);
    assert_eq!(store.sweep(["other"]), 1, "the plugin left the scan");
    store.line("toolkit", "build", "late".to_owned());
    store.clear("toolkit", "build");
    assert!(
        seats(&store).is_empty(),
        "a swept channel stays swept: {:?}",
        seats(&store)
    );
}

/// The unseen-open notice is the store's to say once: the first
/// record answers `true`, every later one `false`.
#[test]
fn an_unseen_open_is_recorded_once() {
    let mut store = OutputChannels::default();
    assert!(
        store.note_opened_unseen(),
        "the first channel opening unseen is news"
    );
    assert!(
        !store.note_opened_unseen(),
        "the next one is not: the notice is said once"
    );
}

/// Sections come in creation order, and reaching for a standing
/// channel again moves nothing.
#[test]
fn sections_come_in_creation_order() {
    let mut store = OutputChannels::default();
    for name in ["deploy", "build", "test"] {
        store.open("toolkit", name, None);
    }
    store.open("toolkit", "deploy", None);
    assert_eq!(
        store
            .sections()
            .map(|section| section.name)
            .collect::<Vec<_>>(),
        vec!["deploy", "build", "test"]
    );
}

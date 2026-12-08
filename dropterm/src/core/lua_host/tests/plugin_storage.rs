use super::*;
// --- state: the resident store and `get` (plugin-storage spec, STO2) ---

/// A scratch root's `plugins/` as the host's plugins dir, so the
/// state file the host derives — the plugins dir's parent's
/// `plugins-state.json` — lands inside the scratch and goes with
/// it. The flat fixtures elsewhere put the plugins dir at the
/// scratch root, whose parent is the shared temp dir; they never
/// call `set`, so nothing ever lands there.
fn state_plugins(root: &TempDir) -> PathBuf {
    let plugins = root.join("plugins");
    fs::create_dir_all(&plugins).expect("create the plugins dir");
    plugins
}

/// The state file a host over [`state_plugins`] reads and writes.
fn state_file(root: &TempDir) -> PathBuf {
    root.join(plugins_manifest::STATE_FILE_NAME)
}

/// Write one fixture script into a plugins dir the caller built
/// ([`state_plugins`]), the dir-per-plugin layout.
fn script_in(plugins: &Path, name: &str, text: &str) {
    let id = name.strip_suffix(".lua").unwrap_or(name);
    let plugin_dir = plugins.join(id);
    fs::create_dir_all(&plugin_dir).expect("create plugin dir");
    fs::write(plugin_dir.join(SCRIPT_FILE_NAME), text).expect("write fixture script");
}

/// Seed a fixture's state file with one plugin's keys.
fn seed_state(root: &TempDir, plugin: &str, rows: &[(&str, serde_json::Value)]) {
    plugins_manifest::write_state(&state_file(root), &state_of(plugin, rows))
        .expect("seed the state file");
}

#[test]
fn state_get_hands_back_what_the_file_holds_at_launch() {
    let root = TempDir::new("state-get");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "counter.lua",
        &format!(
            "{PORT}\n\
                 d.command('show', 'Show the stored values', function()\n\
                   local s = d.state\n\
                   print('runs', s.get('runs'))\n\
                   print('ratio', s.get('ratio'))\n\
                   print('whole', s.get('whole'))\n\
                   print('ok', s.get('ok'))\n\
                   print('name', s.get('name'))\n\
                   local tags = s.get('tags')\n\
                   print('tags', #tags, tags[1], tags[2])\n\
                   local last = s.get('last-run')\n\
                   print('last-run', last.at, last.ok)\n\
                   print('nothing', next(s.get('nothing')))\n\
                   print('empty list', #s.get('empty-list'))\n\
                   print('never set', s.get('never-set'))\n\
                 end)"
        ),
    );
    seed_state(
        &root,
        "counter",
        &[
            ("runs", serde_json::json!(4)),
            ("ratio", serde_json::json!(2.5)),
            ("whole", serde_json::json!(3.0)),
            ("ok", serde_json::json!(true)),
            ("name", serde_json::json!("x")),
            ("tags", serde_json::json!(["a", 1])),
            (
                "last-run",
                serde_json::json!({ "at": 1_735_000_000_i64, "ok": true }),
            ),
            ("nothing", serde_json::json!({})),
            ("empty-list", serde_json::json!([])),
        ],
    );

    let host = LuaHost::new(&plugins);
    run(&host, "show");
    let lines = prints(&logs_until_quiet(&host));
    assert_eq!(
        lines,
        [
            "runs\t4",
            "ratio\t2.5",
            "whole\t3.0",
            "ok\ttrue",
            "name\tx",
            "tags\t2\ta\t1",
            "last-run\t1735000000\ttrue",
            "nothing\tnil",
            "empty list\t0",
            "never set\tnil",
        ]
        .map(str::to_owned),
        "every storable type comes back as itself; an integer stays an integer and a whole float stays a float: {lines:?}"
    );
}

#[test]
fn a_malformed_state_file_costs_its_lines_once_per_host_thread() {
    let root = TempDir::new("state-malformed");
    let plugins = state_plugins(&root);
    script_in(&plugins, "quiet.lua", &format!("{PORT}\nprint('loaded')"));
    fs::write(state_file(&root), "{").expect("a malformed state file");

    let host = LuaHost::new(&plugins);
    emit(&host, "wake");
    // A reload rebuilds the interpreter; the resident store is
    // loaded once, before the first generation.
    host.send(HostCommand::Reload);
    let lines = logs_until_quiet(&host);
    let state_lines: Vec<&String> = lines
        .iter()
        .filter(|line| line.contains("plugins-state.json"))
        .collect();
    assert_eq!(
        state_lines.len(),
        1,
        "the load's line is sent out once, not once per generation: {lines:?}"
    );
    assert!(
        state_lines[0].starts_with("dropterm: plugins: plugins-state.json is not valid JSON: "),
        "the line names the file: {state_lines:?}"
    );
}

#[test]
fn a_table_handed_back_by_state_get_is_a_copy() {
    let root = TempDir::new("state-copy");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('show', 'Show the tags', function()\n\
                   local s = d.state\n\
                   local first = s.get('tags')\n\
                   first[1] = 'changed'\n\
                   print('after the change', s.get('tags')[1])\n\
                   print('a fresh table each call', first ~= s.get('tags'))\n\
                 end)"
        ),
    );
    seed_state(&root, "toolkit", &[("tags", serde_json::json!(["a", 1]))]);

    let host = LuaHost::new(&plugins);
    run(&host, "show");
    let lines = prints(&logs_until_quiet(&host));
    assert_eq!(
        lines,
        ["after the change\ta", "a fresh table each call\ttrue"].map(str::to_owned),
        "a got table is the plugin's own copy: the store only moves through set: {lines:?}"
    );
}

/// A call with no plugin on the frame — a handler whose entry no
/// scan stamped — costs one line and reads nil.
#[test]
fn state_calls_with_no_owner_on_the_frame_drop_with_one_line() {
    let (events_tx, events_rx) = mpsc::channel();
    let frame = Rc::new(TimeoutFrame::new());
    let current_plugin = Rc::new(std::cell::RefCell::new(None));
    let settings: SharedSettings = Rc::new(std::cell::RefCell::new(StoreValues::new()));
    let manifests: SharedManifests = Rc::new(std::cell::RefCell::new(Vec::new()));
    let state: SharedState = Rc::new(std::cell::RefCell::new(ResidentState::default()));
    let tabs: SharedTabs = Rc::new(std::cell::RefCell::new(Vec::new()));
    let tab_snapshot: SharedTabSnapshot = Rc::new(std::cell::RefCell::new(Vec::new()));
    let panels: SharedPanels = Rc::new(std::cell::RefCell::new(Vec::new()));
    let tab_scopes: SharedTabScopes = Rc::new(std::cell::RefCell::new(TabScopes::new()));
    let jobs: SharedJobs = Rc::new(std::cell::RefCell::new(JobTable::new(
        mpsc::channel().0,
        events_tx.clone(),
        JobRegistry::default(),
    )));
    let Some(generation) = Generation::build(
        &events_tx,
        &frame,
        &current_plugin,
        &settings,
        &manifests,
        &state,
        &tabs,
        &tab_snapshot,
        &panels,
        &tab_scopes,
        &jobs,
    ) else {
        panic!("the port installs");
    };
    frame.begin(true, format_args!("a bare unit"));
    generation
        .lua
        .load(
            "local d = require('dropterm')\n\
                 assert(d.state.get('k') == nil)\n\
                 d.state.set('k', 1)\n\
                 d.state.set('k', nil)",
        )
        .set_name("bare")
        .exec()
        .expect("the ownerless calls return instead of raising");
    drop(generation);
    drop(events_tx);
    let events: Vec<HostEvent> = events_rx.try_iter().collect();
    let lines: Vec<&String> = events
        .iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line),
            _ => None,
        })
        .collect();
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("state get dropped: no plugin owns this call"))
            .count(),
        1,
        "the ownerless read costs exactly one line: {lines:?}"
    );
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("state set dropped: no plugin owns this call"))
            .count(),
        2,
        "each ownerless write costs exactly one line: {lines:?}"
    );
    assert!(
        state.borrow().values.is_empty(),
        "no owner on the frame, nothing written"
    );
}

// --- the serde bridge's own rules (plugin-storage spec, STO2) ---

/// What the serde bridge makes of a Lua chunk's return value —
/// the list the state docs are written from: the JSON when it
/// converts, the error's text when it refuses.
fn bridge_json(chunk: &str) -> Result<serde_json::Value, String> {
    let lua = Lua::new();
    let value: Value = lua.load(chunk).eval().expect("the chunk returns a value");
    lua.from_value::<serde_json::Value>(value)
        .map_err(|err| err.to_string())
}

#[test]
fn the_bridge_converts_the_storable_shapes() {
    for (chunk, expected) in [
        ("return true", serde_json::json!(true)),
        ("return false", serde_json::json!(false)),
        ("return 7", serde_json::json!(7)),
        ("return math.maxinteger", serde_json::json!(i64::MAX)),
        ("return math.mininteger", serde_json::json!(i64::MIN)),
        ("return 2.5", serde_json::json!(2.5)),
        ("return 3.0", serde_json::json!(3.0)),
        ("return 'text'", serde_json::json!("text")),
        ("return {}", serde_json::json!({})),
        ("return {1, 2, 'x'}", serde_json::json!([1, 2, "x"])),
        (
            "return {a = 1, b = 'x'}",
            serde_json::json!({ "a": 1, "b": "x" }),
        ),
        (
            "return {list = {1, {deep = true}}, empty = {}, nothing = false}",
            serde_json::json!({ "list": [1, { "deep": true }], "empty": {}, "nothing": false }),
        ),
        (
            "local shared = {1}; return {shared, shared}",
            serde_json::json!([[1], [1]]),
        ),
        (
            "return '\\u{1F600}\\n\"q\"'",
            serde_json::json!("\u{1F600}\n\"q\""),
        ),
    ] {
        assert_eq!(bridge_json(chunk), Ok(expected), "{chunk}");
    }
}

#[test]
fn the_bridge_mangles_the_two_shapes_the_port_refuses_itself() {
    // A table with a border encodes as an array of that length,
    // and its keyed part leaves without a word.
    assert_eq!(bridge_json("return {1, x = 2}"), Ok(serde_json::json!([1])));
    assert_eq!(
        bridge_json("return {[0] = 'z', [1] = 'a'}"),
        Ok(serde_json::json!(["a"]))
    );
    // A number that is not finite reaches serde_json's visitor,
    // which reads it as null.
    assert_eq!(bridge_json("return 0/0"), Ok(serde_json::Value::Null));
    assert_eq!(bridge_json("return 1/0"), Ok(serde_json::Value::Null));
    assert_eq!(bridge_json("return -1/0"), Ok(serde_json::Value::Null));
    assert_eq!(
        bridge_json("return {ratio = 0/0}"),
        Ok(serde_json::json!({ "ratio": null }))
    );
    // A nil at the top of the value reads the same way: why `set`
    // deletes on nil before any conversion.
    assert_eq!(bridge_json("return nil"), Ok(serde_json::Value::Null));
}

#[test]
fn the_bridge_refuses_what_json_cannot_carry() {
    for (chunk, words) in [
        ("return function() end", "unsupported value type `function`"),
        (
            "return {fn = function() end}",
            "unsupported value type `function`",
        ),
        (
            "return coroutine.create(function() end)",
            "unsupported value type `thread`",
        ),
        (
            "local cyclic = {}; cyclic.self = cyclic; return cyclic",
            "recursive table detected",
        ),
        ("return '\\xff'", "byte array"),
        ("return {['\\xff'] = 1}", "byte array"),
        ("return {[3] = 'c'}", "integer `3`"),
        ("return {[true] = 1}", "boolean `true`"),
    ] {
        let refused = bridge_json(chunk).expect_err("the bridge refuses it");
        assert!(refused.contains(words), "{chunk}: {refused}");
    }
}

#[test]
fn the_bridge_caps_nesting_at_128_tables() {
    let nested =
        |depth: usize| format!("local t = 0; for i = 1, {depth} do t = {{t}} end; return t");
    let deepest = bridge_json(&nested(128)).expect("128 tables deep converts");
    let mut depth = 0;
    let mut value = &deepest;
    while let Some(inner) = value.as_array().and_then(|items| items.first()) {
        depth += 1;
        value = inner;
    }
    assert_eq!(
        depth, 128,
        "whole, down to the integer at the bottom: {deepest}"
    );
    assert!(value.is_i64(), "the bottom is the integer: {deepest}");
    let refused = bridge_json(&nested(129)).expect_err("129 tables is past the limit");
    assert!(refused.contains("recursion limit exceeded"), "{refused}");
}

// --- `set`, the vocabulary, and the caps (plugin-storage spec, STO2) ---

/// The log lines the state verbs refused, without the
/// `dropterm: plugins:` prefix.
fn state_refusals(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter(|line| line.contains("state "))
        .map(|line| {
            line.strip_prefix("dropterm: plugins: ")
                .unwrap_or(line)
                .to_owned()
        })
        .collect()
}

#[test]
fn state_set_then_get_in_one_dispatch_and_across_two() {
    let root = TempDir::new("state-set");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "counter.lua",
        &format!(
            "{PORT}\n\
                 d.command('bump', 'Count a run', function()\n\
                   local runs = d.state.get('runs') or 0\n\
                   d.state.set('runs', runs + 1)\n\
                   print('after the set', d.state.get('runs'))\n\
                 end)\n\
                 d.command('read', 'Read the count', function()\n\
                   print('a later dispatch', d.state.get('runs'))\n\
                 end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "bump");
    run(&host, "bump");
    run(&host, "read");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        prints(&lines),
        [
            "after the set\t1",
            "after the set\t2",
            "a later dispatch\t2",
        ]
        .map(str::to_owned),
        "the spec's own example: set then get in one dispatch, still there in the next, counting in integers: {lines:?}"
    );
}

#[test]
fn state_set_with_a_nil_or_an_absent_value_deletes_the_key() {
    let root = TempDir::new("state-delete");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('put', 'Put a list', function()\n\
                   d.state.set('k', {{1, 2}})\n\
                   print('put', #d.state.get('k'))\n\
                 end)\n\
                 d.command('drop-nil', 'Delete with nil', function()\n\
                   d.state.set('k', nil)\n\
                   print('after nil', d.state.get('k'))\n\
                 end)\n\
                 d.command('drop-absent', 'Delete with no value', function()\n\
                   d.state.set('k', 2)\n\
                   d.state.set('k')\n\
                   print('after absent', d.state.get('k'))\n\
                 end)\n\
                 d.command('drop-missing', 'Delete a key never set', function()\n\
                   d.state.set('never-set', nil)\n\
                   print('after a missing key', d.state.get('never-set'))\n\
                 end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    for command in ["put", "drop-nil", "drop-absent", "drop-missing"] {
        run(&host, command);
    }
    // Four commands queued at once: wait for the last publish's
    // line rather than the quiet window, which a host thread
    // starved by the suite's parallel load can reach between
    // dispatches (the runaway tests' own wait, above).
    let mut lines = logs_until(
        &host,
        |line| line.contains("after a missing key"),
        LONG_WAIT,
    );
    lines.extend(logs_until_quiet(&host));
    assert_eq!(
        prints(&lines),
        [
            "put\t2",
            "after nil\tnil",
            "after absent\tnil",
            "after a missing key\tnil",
        ]
        .map(str::to_owned),
        "nil and an absent value both delete: {lines:?}"
    );
    assert!(
        state_refusals(&lines).is_empty(),
        "a delete, even of a key never set, costs nothing: {lines:?}"
    );
}

#[test]
fn a_table_round_trips_through_state() {
    let root = TempDir::new("state-table");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('put', 'Put a table', function()\n\
                   d.state.set('last-run', {{ at = 1735000000, ok = true, tags = {{'a', 1}} }})\n\
                   local got = d.state.get('last-run')\n\
                   print('the table', got.at, got.ok, #got.tags, got.tags[1], got.tags[2])\n\
                   d.state.set('empty', {{}})\n\
                   local empty = d.state.get('empty')\n\
                   print('an empty table', next(empty), type(empty))\n\
                   d.state.set('nested', {{ {{x = 1}}, {{y = 2}} }})\n\
                   print('nested', d.state.get('nested')[2].y)\n\
                 end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "put");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        prints(&lines),
        [
            "the table\t1735000000\ttrue\t2\ta\t1",
            "an empty table\tnil\ttable",
            "nested\t2",
        ]
        .map(str::to_owned),
        "a table comes back with its shape and its types: {lines:?}"
    );
}

/// The isolation pin (plugin-storage spec): each plugin's `runs`
/// is its own, even when one plugin's handler calls the other's.
#[test]
fn two_plugins_are_isolated_by_their_key_including_through_a_nested_emit() {
    let root = TempDir::new("state-isolated");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "a.lua",
        &format!(
            "{PORT}\n\
                 d.command('go', 'Go', function()\n\
                   d.emit('cross', {{}})\n\
                   d.state.set('runs', (d.state.get('runs') or 0) + 1)\n\
                   print('a', d.state.get('runs'))\n\
                 end)"
        ),
    );
    script_in(
        &plugins,
        "b.lua",
        &format!(
            "{PORT}\n\
                 d.on('cross', function()\n\
                   d.state.set('runs', (d.state.get('runs') or 0) + 1)\n\
                   print('b', d.state.get('runs'))\n\
                 end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "go");
    run(&host, "go");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        prints(&lines),
        ["b\t1", "a\t1", "b\t2", "a\t2"].map(str::to_owned),
        "one key name, two counts: the nested handler writes b's, the enclosing handler finds a's again: {lines:?}"
    );
}

#[test]
fn a_set_at_load_time_belongs_to_the_loading_plugin() {
    let root = TempDir::new("state-load-time");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.state.set('loaded-at', 7)\n\
                 d.command('show', 'Show it', function()\n\
                   print('from the load', d.state.get('loaded-at'))\n\
                 end)"
        ),
    );
    script_in(
        &plugins,
        "other.lua",
        &format!(
            "{PORT}\n\
                 d.command('peek', 'Peek', function()\n\
                   print('the other plugin', d.state.get('loaded-at'))\n\
                 end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "show");
    run(&host, "peek");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        prints(&lines),
        ["from the load\t7", "the other plugin\tnil"].map(str::to_owned),
        "a load-time set is the loading plugin's own: {lines:?}"
    );
}

#[test]
fn every_unstorable_value_costs_one_line_and_writes_nothing() {
    let root = TempDir::new("state-unstorable");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 local s = d.state\n\
                 d.command('try', 'Try every bad shape', function()\n\
                   s.set('k', print)\n\
                   print('after the function', s.get('k'))\n\
                   local cyclic = {{}}\n\
                   cyclic.self = cyclic\n\
                   s.set('k', cyclic)\n\
                   print('after the cyclic table', s.get('k'))\n\
                   s.set('k', {{1, x = 2}})\n\
                   print('after the mixed table', s.get('k'))\n\
                   s.set('k', 0 / 0)\n\
                   print('after the nan', s.get('k'))\n\
                   s.set('k', 1 / 0)\n\
                   print('after the infinity', s.get('k'))\n\
                   s.set('k', {{ok = true, bad = print}})\n\
                   print('after the nested function', s.get('k'))\n\
                   s.set('k', {{[0] = 'z'}})\n\
                   print('after the zero key', s.get('k'))\n\
                   s.set('k', {{[true] = 1}})\n\
                   print('after the boolean key', s.get('k'))\n\
                   s.set('k', '\\xff')\n\
                   print('after the byte string', s.get('k'))\n\
                   s.set('k', coroutine.create(function() end))\n\
                   print('after the thread', s.get('k'))\n\
                 end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "try");
    let lines = logs_until_quiet(&host);
    let refused = "state set rejected for 'toolkit' ('k'): ";
    assert_eq!(
        state_refusals(&lines),
        [
            format!("{refused}a value of type function cannot be stored"),
            format!("{refused}a table that contains itself cannot be stored"),
            format!(
                "{refused}a table must be an array (keys exactly 1..n) or an object (string keys only)"
            ),
            format!("{refused}a number must be finite"),
            format!("{refused}a number must be finite"),
            format!("{refused}a value of type function cannot be stored"),
            format!(
                "{refused}a table must be an array (keys exactly 1..n) or an object (string keys only)"
            ),
            format!(
                "{refused}a table must be an array (keys exactly 1..n) or an object (string keys only)"
            ),
            format!("{refused}a string must be UTF-8 text"),
            format!("{refused}a value of type thread cannot be stored"),
        ],
        "one line per refused shape, each naming the plugin, the key, and the reason: {lines:?}"
    );
    assert_eq!(
        prints(&lines),
        [
            "after the function\tnil",
            "after the cyclic table\tnil",
            "after the mixed table\tnil",
            "after the nan\tnil",
            "after the infinity\tnil",
            "after the nested function\tnil",
            "after the zero key\tnil",
            "after the boolean key\tnil",
            "after the byte string\tnil",
            "after the thread\tnil",
        ]
        .map(str::to_owned),
        "the handler runs on past every refusal, and nothing landed: {lines:?}"
    );
}

#[test]
fn a_wrong_shaped_state_key_costs_one_line_on_both_verbs() {
    let root = TempDir::new("state-bad-key");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 local s = d.state\n\
                 d.command('try', 'Try bad keys', function()\n\
                   print('a number key reads', s.get(42))\n\
                   s.set(42, 'v')\n\
                   print('after the number key', s.get('42'))\n\
                   print('a missing key reads', s.get())\n\
                   s.set()\n\
                   print('after the missing key', s.get('v'))\n\
                   print('a byte string key reads', s.get('\\xff'))\n\
                   s.set('\\xff', 'v')\n\
                   print('after the byte string key', s.get('v'))\n\
                   print('a table key reads', s.get({{}}))\n\
                   print('the store', s.get('42'), s.get('v'))\n\
                 end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "try");
    let lines = logs_until_quiet(&host);
    assert_eq!(
        state_refusals(&lines),
        [
            "state key rejected: the key is of type integer, not string",
            "state key rejected: the key is of type integer, not string",
            "state key rejected: the key is of type nil, not string",
            "state key rejected: the key is of type nil, not string",
            "state key rejected: the key is not UTF-8 text",
            "state key rejected: the key is not UTF-8 text",
            "state key rejected: the key is of type table, not string",
        ]
        .map(str::to_owned),
        "one line per bad key on either verb, and a number is never coerced into a key: {lines:?}"
    );
    assert_eq!(
        prints(&lines),
        [
            "a number key reads\tnil",
            "after the number key\tnil",
            "a missing key reads\tnil",
            "after the missing key\tnil",
            "a byte string key reads\tnil",
            "after the byte string key\tnil",
            "a table key reads\tnil",
            "the store\tnil\tnil",
        ]
        .map(str::to_owned),
        "the handler runs on, and nothing landed: {lines:?}"
    );
}

#[test]
fn the_state_caps_refuse_one_line_each_and_pass_at_their_boundary() {
    let root = TempDir::new("state-caps");
    let plugins = state_plugins(&root);
    let key_cap = plugins_manifest::MAX_STATE_KEY_BYTES;
    let value_cap = plugins_manifest::MAX_STATE_VALUE_BYTES;
    // The plugin holds two keys when the loop starts (`fits` and
    // `blob`), so k1..k254 fill the count to its cap exactly.
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 local s = d.state\n\
                 local fits = string.rep('k', {key_cap})\n\
                 local overlong = string.rep('k', {})\n\
                 d.command('try', 'Ride the caps', function()\n\
                   s.set(fits, 'fits')\n\
                   print('the 128-byte key', s.get(fits))\n\
                   s.set(overlong, 'v')\n\
                   print('after the 129-byte key', s.get(overlong))\n\
                   s.set('blob', string.rep('x', {}))\n\
                   print('the value at the cap', #s.get('blob'))\n\
                   s.set('blob', string.rep('x', {}))\n\
                   print('after the value past the cap', #s.get('blob'))\n\
                   for i = 1, 254 do s.set('k' .. i, i) end\n\
                   s.set('k1', 'again')\n\
                   print('the overwrite at the count cap', s.get('k1'))\n\
                   s.set('one-too-many', 1)\n\
                   print('after the 257th key', s.get('one-too-many'))\n\
                 end)",
            key_cap + 1,
            value_cap - 2,
            value_cap - 1,
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "try");
    let lines = logs_until_quiet(&host);
    let refused = "state set rejected for 'toolkit' (";
    assert_eq!(
        state_refusals(&lines),
        [
            format!(
                "{refused}'{}'): a key is at most 128 bytes",
                "k".repeat(key_cap + 1)
            ),
            format!("{refused}'blob'): a value is at most 65536 bytes of JSON"),
            format!("{refused}'one-too-many'): a plugin keeps at most 256 keys"),
        ],
        "three refusals for the three rides past a cap: {lines:?}"
    );
    assert_eq!(
        prints(&lines),
        [
            "the 128-byte key\tfits",
            "after the 129-byte key\tnil",
            "the value at the cap\t65534",
            "after the value past the cap\t65534",
            "the overwrite at the count cap\tagain",
            "after the 257th key\tnil",
        ]
        .map(str::to_owned),
        "each cap passes on one side and refuses on the other; a refused write leaves what stood: {lines:?}"
    );
}

// --- durability: the dirty mark and its flush (plugin-storage spec, STO3) ---

/// One plugin's keys as the state file should hold them.
fn state_of(plugin: &str, rows: &[(&str, serde_json::Value)]) -> StateValues {
    StateValues::from([(
        plugin.to_owned(),
        rows.iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect(),
    )])
}

/// Wait for a fixture's state file to appear (a flush may still be
/// under way) and read it back through the tolerant reader.
fn state_on_disk(root: &TempDir) -> StateValues {
    let deadline = Instant::now() + LONG_WAIT;
    loop {
        if state_file(root).is_file() {
            let (values, logs) = plugins_manifest::read_state(&state_file(root));
            assert!(logs.is_empty(), "{logs:?}");
            return values;
        }
        assert!(
            Instant::now() < deadline,
            "the state file never appeared: {}",
            state_file(root).display()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// One unit, five writes, one flush — and none of it before the
/// unit ends. The handler blocks inside a C call (reading a pipe
/// from a shell that waits for a file the test creates), so the
/// test can look at the disk while the unit is still open.
#[test]
fn a_units_writes_land_once_and_only_once_the_unit_ends() {
    let root = TempDir::new("state-one-write");
    let plugins = state_plugins(&root);
    let gate = root.join("gate");
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('burst', 'Five writes', function()\n\
                   for i = 1, 5 do d.state.set('k' .. i, i) end\n\
                   print('half', 5)\n\
                   local release = io.popen('while [ ! -e \"{gate}\" ]; do sleep 0.01; done')\n\
                   release:read('a')\n\
                   release:close()\n\
                   print('done', 5)\n\
                 end)",
            gate = gate.display(),
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "burst");
    let lines = logs_until(&host, |line| line.contains("half\t5"), LONG_WAIT);
    // The unit is open: the handler is back in Lua or inside its
    // C call, and cannot return until the gate file exists.
    let on_disk = fs::read(state_file(&root)).ok();
    fs::write(&gate, "").expect("open the gate");
    assert_eq!(
        on_disk, None,
        "nothing reaches the disk while the unit is open: {lines:?}"
    );
    logs_until(&host, |line| line.contains("done\t5"), LONG_WAIT);
    assert_eq!(
        state_on_disk(&root),
        state_of(
            "toolkit",
            &[
                ("k1", serde_json::json!(1)),
                ("k2", serde_json::json!(2)),
                ("k3", serde_json::json!(3)),
                ("k4", serde_json::json!(4)),
                ("k5", serde_json::json!(5)),
            ]
        ),
        "the unit's five writes land together once it ends"
    );
}

#[test]
fn a_value_survives_a_reload_and_reads_in_the_next_dispatch() {
    let root = TempDir::new("state-reload");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('put', 'Put a value', function() d.state.set('k', 'v') end)\n\
                 d.command('take', 'Take it', function() print('take', d.state.get('k')) end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "put");
    let mut lines = logs_until_quiet(&host);
    host.send(HostCommand::Reload);
    lines.extend(logs_until_quiet(&host));
    run(&host, "take");
    lines.extend(logs_until_quiet(&host));
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("loaded toolkit"))
            .count(),
        2,
        "the reload re-ran the script on a fresh interpreter: {lines:?}"
    );
    assert_eq!(
        prints(&lines),
        ["take\tv"].map(str::to_owned),
        "the rebuilt interpreter's handler reads what the old one wrote: {lines:?}"
    );
    assert_eq!(
        state_on_disk(&root),
        state_of("toolkit", &[("k", serde_json::json!("v"))])
    );
}

/// The hard-cap path: a handler that writes and then spins is
/// aborted and its interpreter torn down — the write is on disk
/// all the same, and the rebuilt generation reads it.
#[test]
fn a_write_before_a_runaway_handler_survives_the_hard_cap_on_disk() {
    let root = TempDir::new("state-hard-cap");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('spin', 'Write, then spin', function()\n\
                   d.state.set('k', 'kept')\n\
                   while true do end\n\
                 end)\n\
                 d.command('take', 'Take it', function() print('take', d.state.get('k')) end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "spin");
    let mut lines = logs_until(
        &host,
        |line| line.contains("ran past the hard cap"),
        LONG_WAIT,
    );
    lines.extend(logs_until_quiet(&host));
    assert_eq!(
        state_on_disk(&root),
        state_of("toolkit", &[("k", serde_json::json!("kept"))]),
        "the write is on disk though its handler never returned: {lines:?}"
    );
    run(&host, "take");
    lines.extend(logs_until_quiet(&host));
    assert_eq!(
        prints(&lines),
        ["take\tkept"].map(str::to_owned),
        "and the rebuilt generation still reads it: {lines:?}"
    );
}

#[test]
fn dropping_the_host_handle_flushes_a_pending_set() {
    let root = TempDir::new("state-drop");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('put', 'Put a value', function()\n\
                   d.state.set('k', 'v')\n\
                   print('put', 'v')\n\
                 end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "put");
    logs_until(&host, |line| line.contains("put\tv"), LONG_WAIT);
    drop(host);
    assert_eq!(
        state_on_disk(&root),
        state_of("toolkit", &[("k", serde_json::json!("v"))]),
        "the thread's exit leaves no write behind"
    );
}

#[test]
fn a_failed_flush_costs_one_line_and_the_next_unit_retries() {
    let root = TempDir::new("state-failed-flush");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('put', 'Put a value', function()\n\
                   d.state.set('k', 'v')\n\
                   print('put', 'v')\n\
                 end)\n\
                 d.command('noop', 'Write nothing', function() print('noop') end)"
        ),
    );
    // The temp path occupied by a directory: no write can start.
    let temp = root
        .0
        .join(format!("{}.tmp", plugins_manifest::STATE_FILE_NAME));
    fs::create_dir_all(&temp).expect("the temp path as a directory");

    let host = LuaHost::new(&plugins);
    run(&host, "put");
    let mut lines = logs_until(
        &host,
        |line| line.contains("plugins-state.json would not write"),
        LONG_WAIT,
    );
    assert!(
        !state_file(&root).exists(),
        "a failed write lands nothing: {lines:?}"
    );
    fs::remove_dir(&temp).expect("clear the temp path");
    run(&host, "noop");
    lines.extend(logs_until_quiet(&host));
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("would not write"))
            .count(),
        1,
        "one line for the failed unit, and none once the retry lands: {lines:?}"
    );
    assert_eq!(
        state_on_disk(&root),
        state_of("toolkit", &[("k", serde_json::json!("v"))]),
        "the next unit retries the write it still owes, though it wrote nothing itself: {lines:?}"
    );
}

#[test]
fn a_unit_without_a_write_writes_nothing() {
    let root = TempDir::new("state-clean");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('put', 'Put a value', function() d.state.set('k', 'v') end)\n\
                 d.command('noop', 'Write nothing', function() print('noop') end)"
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "put");
    logs_until_quiet(&host);
    assert_eq!(
        state_on_disk(&root),
        state_of("toolkit", &[("k", serde_json::json!("v"))])
    );
    fs::remove_file(state_file(&root)).expect("take the file away");
    run(&host, "noop");
    let lines = logs_until_quiet(&host);
    assert!(
        !state_file(&root).exists(),
        "a unit that wrote nothing costs no write: {lines:?}"
    );
}

/// The orphan rule (plugin-storage spec): nothing deletes stored
/// data because a directory went missing — a block whose plugin is
/// gone stays through another plugin's write — while a plugin that
/// deletes its own last key takes its own block with it.
#[test]
fn a_removed_plugins_block_stays_and_an_emptied_block_leaves() {
    let root = TempDir::new("state-orphans");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 d.command('put', 'Put a value', function() d.state.set('x', 1) end)\n\
                 d.command('drop', 'Delete it', function() d.state.set('x', nil) end)"
        ),
    );
    seed_state(&root, "gone", &[("k", serde_json::json!(1))]);

    let host = LuaHost::new(&plugins);
    run(&host, "put");
    logs_until_quiet(&host);
    let mut expected = state_of("gone", &[("k", serde_json::json!(1))]);
    expected.extend(state_of("toolkit", &[("x", serde_json::json!(1))]));
    assert_eq!(
        state_on_disk(&root),
        expected,
        "a missing directory costs a plugin nothing, through another plugin's write"
    );
    run(&host, "drop");
    logs_until_quiet(&host);
    assert_eq!(
        state_on_disk(&root),
        state_of("gone", &[("k", serde_json::json!(1))]),
        "the emptied block leaves the file; the removed plugin's stays"
    );
}

// --- the owner's walk fixture, run headlessly (plugin-storage spec, STO4) ---

/// The docs' State example, lifted from docs/docs/plugin-state.md: the
/// first fenced Lua block of its State section, so the walk fixture
/// runs what the docs teach and not a copy that could drift.
fn docs_state_example() -> &'static str {
    let docs = include_str!("../../../../../docs/docs/plugin-state.md");
    let (_, rest) = docs
        .split_once("\n## State\n")
        .expect("the docs carry the State section");
    let (_, block) = rest
        .split_once("```lua\n")
        .expect("the section opens with its example");
    block
        .split_once("```")
        .expect("the example's fence closes")
        .0
        .trim_end()
}

/// One walk fixture plugin, the files the chunk's handoff shows: a
/// manifest declaring one command, and a script whose handler runs
/// the docs' State example — the example's first line is the
/// script's header — and prints the count it just stored.
fn walk_plugin(plugins: &Path, id: &str, name: &str, command: &str) {
    let (header, example) = docs_state_example()
        .split_once('\n')
        .expect("the example is several lines");
    let dir = plugins.join(id);
    fs::create_dir_all(&dir).expect("create the plugin dir");
    fs::write(
            dir.join(plugins_manifest::MANIFEST_FILE_NAME),
            format!(
                "{{\n  \"name\": \"{name}\",\n  \"commands\": [\n    {{ \"id\": \"{command}\", \"description\": \"{name}: {command}\" }}\n  ]\n}}\n"
            ),
        )
        .expect("write the manifest");
    fs::write(
        dir.join(SCRIPT_FILE_NAME),
        format!(
            "{header}\n\n\
                 dropterm.command('{command}', '{name}: {command}', function()\n\
                 {example}\n\
                 print('runs', dropterm.state.get('runs'))\n\
                 end)\n"
        ),
    )
    .expect("write the script");
}

/// The walk of Checkpoint STO-C, headlessly: three presses, a
/// quit, a relaunch, a fourth press — 1, 2, 3, then 4 — and a
/// second plugin with the same handler and the same key starting
/// from its own 1; the file holds both plugins' blocks.
#[test]
fn the_walk_fixture_counts_per_plugin_and_across_a_relaunch() {
    let root = TempDir::new("state-walk-fixture");
    let plugins = state_plugins(&root);
    walk_plugin(&plugins, "state-walk", "State walk", "run");
    walk_plugin(&plugins, "state-walk-two", "State walk two", "run-too");

    let host = LuaHost::new(&plugins);
    for _ in 0..3 {
        run(&host, "run");
    }
    // Three presses queued at once: wait for the third publish's
    // line rather than the quiet window, which a starved host
    // thread can reach between dispatches (the delete pin above
    // waits the same way).
    let mut lines = logs_until(&host, |line| line.contains("runs\t3"), LONG_WAIT);
    lines.extend(logs_until_quiet(&host));
    // Quit, and relaunch over the same plugins dir. The handle's
    // drop does not end the thread, which holds a command sender of
    // its own and stays parked on its next command. The store lands
    // by the loop's own flush, at the end of the unit that printed,
    // a whole-file write of this host's store, and the line above
    // can be read before that flush has run. So the wait below holds
    // the relaunch until the file holds runs at 3: past it the first
    // host writes nothing more, its store clean and nothing left to
    // cross, and the second host's blocks cannot be clobbered by a
    // whole-file write arriving late.
    drop(host);
    let exit_flush = Instant::now() + LONG_WAIT;
    loop {
        let landed = state_file(&root).is_file().then(|| {
            let (values, logs) = plugins_manifest::read_state(&state_file(&root));
            assert!(logs.is_empty(), "{logs:?}");
            values["state-walk"]["runs"] == serde_json::json!(3)
        });
        if landed == Some(true) {
            break;
        }
        assert!(
            Instant::now() < exit_flush,
            "the first host's flush never landed: {lines:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let host = LuaHost::new(&plugins);
    run(&host, "run");
    run(&host, "run-too");
    // The second plugin's first publish is the last line this
    // launch writes: wait for it, then drain the rest.
    lines.extend(logs_until(
        &host,
        |line| line.contains("runs\t1"),
        LONG_WAIT,
    ));
    lines.extend(logs_until_quiet(&host));
    assert_eq!(
        prints(&lines),
        ["runs\t1", "runs\t2", "runs\t3", "runs\t4", "runs\t1",].map(str::to_owned),
        "three presses, a relaunch, a fourth; then the second plugin's own first: {lines:?}"
    );
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains("state-walk: activating for command 'run'"))
            .count(),
        2,
        "each launch's first press pays the load, on the lazy activation path the owner's press takes: {lines:?}"
    );
    let on_disk = state_on_disk(&root);
    assert_eq!(
        on_disk.keys().collect::<Vec<_>>(),
        ["state-walk", "state-walk-two"]
    );
    assert_eq!(
        on_disk["state-walk"]["runs"],
        serde_json::json!(4),
        "an integer in the file: {on_disk:?}"
    );
    assert_eq!(on_disk["state-walk-two"]["runs"], serde_json::json!(1));
    let last_run = on_disk["state-walk"]["last-run"]
        .as_object()
        .expect("the example stores a table");
    assert_eq!(
        last_run.len(),
        2,
        "the example's last-run shape, in whatever order the script's table yielded it: {last_run:?}"
    );
    assert!(
        last_run["at"].is_i64(),
        "os.time() stays an integer: {last_run:?}"
    );
    assert_eq!(last_run["ok"], serde_json::json!(true));
}

/// Walk row 3, headlessly: a handler whose whole body is one bad
/// `set` costs exactly one line per press, and the press leaves the
/// file as it found it.
#[test]
fn the_walks_wrong_shape_row_costs_one_line_and_leaves_the_file_as_it_was() {
    let root = TempDir::new("state-walk-bad-shape");
    let plugins = state_plugins(&root);
    walk_plugin(&plugins, "state-walk", "State walk", "run");
    let host = LuaHost::new(&plugins);
    // One good press first, so the file holds something to keep.
    run(&host, "run");
    logs_until_quiet(&host);
    let before = fs::read(state_file(&root)).expect("the file holds the first press");

    // The handoff's edit, and the reload a save triggers in the app.
    fs::write(
        plugins.join("state-walk").join(SCRIPT_FILE_NAME),
        format!(
            "{PORT}\n\
                 d.command('run', 'State walk: run', function() d.state.set('x', print) end)\n"
        ),
    )
    .expect("the edited handler");
    host.send(HostCommand::Reload);
    logs_until_quiet(&host);

    run(&host, "run");
    let lines = logs_until_quiet(&host);
    assert_eq!(
            lines,
            ["dropterm: plugins: state set rejected for 'state-walk' ('x'): a value of type function cannot be stored"]
                .map(str::to_owned),
            "one press, one dropterm: line, and it is the refusal itself: {lines:?}"
        );
    let after = fs::read(state_file(&root)).expect("the file still stands");
    assert_eq!(
        after, before,
        "the refused press leaves the file as it found it"
    );
}

/// The nesting cap is what the file can hold: a value at the cap
/// round-trips through the disk and a relaunch, and one table
/// deeper is refused before it can make the file unreadable.
#[test]
fn a_value_at_the_nesting_cap_round_trips_through_the_file_and_one_deeper_is_refused() {
    let root = TempDir::new("state-depth");
    let plugins = state_plugins(&root);
    script_in(
        &plugins,
        "toolkit.lua",
        &format!(
            "{PORT}\n\
                 local function nested(depth)\n\
                   local t = 'bottom'\n\
                   for _ = 1, depth do t = {{t}} end\n\
                   return t\n\
                 end\n\
                 d.command('put', 'Put nested values', function()\n\
                   d.state.set('at-cap', nested({cap}))\n\
                   d.state.set('one-deeper', nested({deeper}))\n\
                 end)\n\
                 d.command('take', 'Read it back', function()\n\
                   local value = d.state.get('at-cap')\n\
                   local depth = 0\n\
                   while type(value) == 'table' do depth = depth + 1; value = value[1] end\n\
                   print('the depth', depth, value)\n\
                   print('one deeper', d.state.get('one-deeper'))\n\
                 end)",
            cap = MAX_STATE_DEPTH,
            deeper = MAX_STATE_DEPTH + 1,
        ),
    );

    let host = LuaHost::new(&plugins);
    run(&host, "put");
    let mut lines = logs_until_quiet(&host);
    // Quit, and relaunch over the same plugins dir: the file must
    // read back whole, the deep value inside it.
    drop(host);
    let host = LuaHost::new(&plugins);
    run(&host, "take");
    lines.extend(logs_until_quiet(&host));
    assert_eq!(
        state_refusals(&lines),
        [format!(
            "state set rejected for 'toolkit' ('one-deeper'): a value may nest at most {MAX_STATE_DEPTH} tables deep"
        )],
        "one table deeper than the cap is refused, at its one line: {lines:?}"
    );
    assert_eq!(
        prints(&lines),
        [
            format!("the depth\t{MAX_STATE_DEPTH}\tbottom"),
            "one deeper\tnil".to_owned(),
        ],
        "the value at the cap comes back from the file as deep as it went in: {lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.contains("is not valid JSON")),
        "a value the port admits must never make the file unreadable: {lines:?}"
    );
}

use super::*;
// --- background jobs (plugin-jobs spec) ---

/// A plugin that starts `echo hi` on `go` and hands what its `done`
/// handler receives to `body`. The streams are read as their bytes:
/// `%q` keeps a real newline, which one log line cannot carry.
fn echo_script(body: &str) -> String {
    format!(
        "{PORT}\n\
         d.on('go', function() d.spawn('echo hi', {{ event = 'done' }}) end)\n\
         d.on('done', function(p)\n\
           local out = {{ p.stdout:byte(1, -1) }}\n\
           local err = {{ p.stderr:byte(1, -1) }}\n\
           {body}\n\
         end)"
    )
}

/// `echo hi`'s result as [`echo_script`] prints it: the exit code,
/// stdout as its byte count and bytes, stderr as its count.
const ECHO_RESULT: &str = "result\t0\t3\t104 105 10\t0\tfalse";

#[test]
fn an_echo_job_delivers_its_result_under_the_named_event() {
    // Criterion 3 (plugin-jobs): `echo hi` lands `stdout` of "hi\n",
    // `exit_code` of 0, an empty `stderr` and `timed_out` of false,
    // under the name the options gave. The handler that ran is the one
    // registered for `done`, so the event is the named one.
    let dir = TempDir::new("job-echo");
    script(
        &dir,
        "worker.lua",
        &echo_script(
            "print('result', p.exit_code, #out, table.concat(out, ' '), #err, p.timed_out)",
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "go");
    let lines = logs_until(&host, |line| line.contains("result"), LONG_WAIT);
    assert_eq!(
        prints(&lines),
        [ECHO_RESULT],
        "the named event carries echo's result: {lines:?}"
    );
}

#[test]
fn the_result_payload_carries_exactly_the_pinned_keyset() {
    // Criterion 3: the Lua side of the keyset pin. `JobResult` on the
    // Rust side and the stub's `dropterm.JobResult` carry the same five.
    let dir = TempDir::new("job-keyset");
    script(
        &dir,
        "worker.lua",
        &echo_script(
            "local keys = {}\n\
             for key in pairs(p) do keys[#keys + 1] = key end\n\
             table.sort(keys)\n\
             print('keys', #keys, table.concat(keys, ','))",
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "go");
    let lines = logs_until(&host, |line| line.contains("keys"), LONG_WAIT);
    assert_eq!(
        prints(&lines),
        ["keys\t5\texit_code,id,stderr,stdout,timed_out"],
        "the result carries exactly the five pinned keys: {lines:?}"
    );
}

#[test]
fn spawn_returns_a_fresh_number_at_once() {
    // Criteria 1 and 2: the id comes back while the command still
    // runs, so the handler's next statement prints before the result
    // does, and two spawns in one handler answer two different
    // numbers.
    let dir = TempDir::new("job-at-once");
    script(
        &dir,
        "worker.lua",
        &format!(
            "{PORT}\n\
             d.on('go', function()\n\
               local a = d.spawn('sleep 1', {{ event = 'done' }})\n\
               local b = d.spawn('sleep 1', {{ event = 'done' }})\n\
               print('ids', type(a), type(b), a ~= b)\n\
             end)\n\
             d.on('done', function() print('done', 'arrived') end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "go");
    let lines = logs_until(
        &host,
        |line| line.ends_with("dropterm: plugins: done\tarrived"),
        LONG_WAIT,
    );
    assert_eq!(
        prints(&lines),
        ["ids\tnumber\tnumber\ttrue", "done\tarrived"],
        "the ids print ahead of the first result, and differ: {lines:?}"
    );
}

#[test]
fn each_bad_spawn_shape_costs_one_line_and_returns_nil() {
    // Criterion 1: every bad shape answers nil at exactly one line, the
    // first problem found in the fixed order (command, options table,
    // unknown key, `event`, `timeout`), so a doubly bad call costs one
    // line too, and nothing starts. A value's type is Lua's own word
    // for it: an integer and a float are both refused as a command.
    let dir = TempDir::new("job-bad-shape");
    script(
        &dir,
        "worker.lua",
        &format!(
            "{PORT}\n\
             d.on('done', function() print('RAN') end)\n\
             d.on('go', function()\n\
               local nils = 0\n\
               local function refused(x) if x == nil then nils = nils + 1 end end\n\
               refused(d.spawn(7, {{ event = 'done' }}))\n\
               refused(d.spawn('echo hi'))\n\
               refused(d.spawn('echo hi', 'done'))\n\
               refused(d.spawn('echo hi', {{ event = 'done', loud = true }}))\n\
               refused(d.spawn('echo hi', {{ loud = true }}))\n\
               refused(d.spawn('echo hi', {{ [1] = true, event = 'done' }}))\n\
               refused(d.spawn('echo hi', {{ timeout = 5 }}))\n\
               refused(d.spawn('echo hi', {{ event = 7 }}))\n\
               refused(d.spawn('echo hi', {{ event = 'done', timeout = '5' }}))\n\
               refused(d.spawn(7.5, 'done'))\n\
               print('refused', nils)\n\
             end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "go");
    let lines = logs_until(&host, |line| line.contains("refused"), LONG_WAIT);
    assert_eq!(
        prints(&lines),
        ["refused\t10"],
        "every bad call answers nil: {lines:?}"
    );
    let bare = bare_lines(&lines);
    let refusals: Vec<&str> = bare
        .iter()
        .filter(|line| line.starts_with("spawn "))
        .copied()
        .collect();
    assert_eq!(
        refusals,
        [
            "spawn rejected: the command is of type integer, not string",
            "spawn rejected: the options are missing",
            "spawn rejected: the options are a string, not a table",
            "spawn rejected: unknown option 'loud' (event, timeout)",
            "spawn rejected: unknown option 'loud' (event, timeout)",
            "spawn rejected: an option key is of type integer, not string",
            "spawn rejected: the event is missing",
            "spawn rejected: the event is of type integer, not string",
            "spawn rejected: timeout is of type string, not number",
            "spawn rejected: the command is of type number, not string",
        ],
        "one line a bad call, the first problem found: {bare:?}"
    );
    assert!(
        !bare.iter().any(|line| line.contains("RAN")),
        "no refused call started a job: {bare:?}"
    );
}

#[test]
fn a_job_that_cannot_start_reports_the_minus_one_shape() {
    // Criterion 3: a job whose shell cannot start reports `exit_code`
    // of -1, an empty `stdout`, the error in `stderr` and `timed_out`
    // of false, at exactly one line. The runner is its own function
    // over program and arguments, so the dead shell is passed in.
    let (events, drained) = mpsc::channel();
    let result = run_job(
        7,
        "/dropterm-not-a-real-shell",
        &["-c"],
        "echo hi",
        Duration::from_secs(30),
        &events,
        &JobRegistry::default(),
    );
    assert_eq!(result.id, 7);
    assert_eq!(result.exit_code, -1, "{result:?}");
    assert_eq!(result.stdout, "", "{result:?}");
    assert!(
        result.stderr.contains("No such file or directory"),
        "the error rides stderr: {:?}",
        result.stderr
    );
    assert!(!result.timed_out, "{result:?}");
    let lines: Vec<String> = drained
        .try_iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line),
            _ => None,
        })
        .collect();
    assert_eq!(
        lines.len(),
        1,
        "the failed start costs exactly one line: {lines:?}"
    );
    assert!(
        lines[0].starts_with("dropterm: plugins: job 7 could not start: "),
        "{}",
        lines[0]
    );
}

#[test]
fn a_job_past_its_timeout_reports_timed_out_and_ends_near_it() {
    // Criterion 7: a fired timeout ends the command, so `sleep 5` under
    // a limit of one second reports `timed_out` of true near its limit,
    // well short of the command's own five. The wait gives a loaded
    // machine three seconds; a timeout that never fired would keep it
    // waiting for the sleep to end.
    let dir = TempDir::new("job-timeout");
    script(
        &dir,
        "worker.lua",
        &format!(
            "{PORT}\n\
             d.on('go', function() d.spawn('sleep 5', {{ event = 'done', timeout = 1 }}) end)\n\
             d.on('done', function(p)\n\
               print('result', p.exit_code, p.timed_out, #p.stdout, #p.stderr)\n\
             end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "go");
    let lines = logs_until(
        &host,
        |line| line.contains("result"),
        Duration::from_secs(3),
    );
    assert_eq!(
        prints(&lines),
        ["result\t-1\ttrue\t0\t0"],
        "the timeout ended sleep 5: {lines:?}"
    );
}

#[test]
fn a_job_writing_to_both_streams_finishes_and_each_stream_is_cut_at_the_cap() {
    // Criterion 7: both streams are read at the same time, so two
    // writers of 200 KiB each finish, and each delivers the first
    // 65536 bytes whole. The command is a Lua long string, so the
    // backslash `tr` reads reaches the shell as written.
    let dir = TempDir::new("job-stream-cap");
    script(
        &dir,
        "worker.lua",
        &format!(
            r"{PORT}
d.on('go', function()
  d.spawn([[( head -c 204800 /dev/zero | tr '\0' a ) & ( head -c 204800 /dev/zero | tr '\0' b >&2 ) & wait]], {{ event = 'done' }})
end)
d.on('done', function(p)
  print('cut', #p.stdout, #p.stderr, p.stdout:match('^a+$') ~= nil, p.stderr:match('^b+$') ~= nil, p.exit_code, p.timed_out)
end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "go");
    let lines = logs_until(&host, |line| line.contains("cut\t"), LONG_WAIT);
    assert_eq!(
        prints(&lines),
        ["cut\t65536\t65536\ttrue\ttrue\t0\tfalse"],
        "each stream is cut at 64 KiB: {lines:?}"
    );
}

#[test]
fn the_seventeenth_concurrent_job_returns_nil_with_one_line() {
    // Criterion 7: at most 16 jobs run at once. With 16 `sleep 1` jobs
    // standing the seventeenth `spawn` answers nil at exactly one line,
    // and the count frees when a result is delivered: the first `done`
    // lets the next spawn through, whose result then arrives.
    let dir = TempDir::new("job-ceiling");
    script(
        &dir,
        "worker.lua",
        &format!(
            "{PORT}\n\
             d.on('go', function()\n\
               local ids = {{}}\n\
               for i = 1, 16 do ids[i] = d.spawn('sleep 1', {{ event = 'done' }}) end\n\
               local seventeenth = d.spawn('echo late', {{ event = 'done' }})\n\
               print('standing', #ids, seventeenth)\n\
             end)\n\
             local freed = false\n\
             d.on('done', function()\n\
               if freed then return end\n\
               freed = true\n\
               print('freed', d.spawn('echo next', {{ event = 'later' }}) ~= nil)\n\
             end)\n\
             d.on('later', function(p) print('later', p.stdout == 'next\\n') end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "go");
    let lines = logs_until(
        &host,
        |line| line.ends_with("dropterm: plugins: later\ttrue"),
        LONG_WAIT,
    );
    assert_eq!(
        prints(&lines),
        ["standing\t16\tnil", "freed\ttrue", "later\ttrue"],
        "the seventeenth is refused, and a delivered result frees a place: {lines:?}"
    );
    let bare = bare_lines(&lines);
    let refusals: Vec<&str> = bare
        .iter()
        .filter(|line| line.starts_with("spawn "))
        .copied()
        .collect();
    assert_eq!(
        refusals,
        ["spawn rejected: 16 jobs already run"],
        "the refusal is exactly one line: {bare:?}"
    );
}

#[test]
fn a_timeout_outside_the_range_clamps_with_one_line() {
    // Criterion 7: 900 clamps to 600 and the job still runs, 900's
    // line naming the clamp; -5 clamps to 0 and the job is killed at
    // once. The two results land in either order.
    let dir = TempDir::new("job-clamp");
    script(
        &dir,
        "worker.lua",
        &format!(
            "{PORT}\n\
             d.on('go', function()\n\
               d.spawn('echo hi', {{ event = 'high', timeout = 900 }})\n\
               d.spawn('sleep 30', {{ event = 'low', timeout = -5 }})\n\
             end)\n\
             d.on('high', function(p) print('high', p.exit_code, p.timed_out, #p.stdout) end)\n\
             d.on('low', function(p) print('low', p.timed_out, #p.stdout, #p.stderr) end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "go");
    let seen = Cell::new([false; 2]);
    let lines = logs_until(
        &host,
        |line| {
            let mut arrived = seen.get();
            arrived[0] |= line.contains("plugins: high\t");
            arrived[1] |= line.contains("plugins: low\t");
            seen.set(arrived);
            arrived.iter().all(|here| *here)
        },
        LONG_WAIT,
    );
    let mut results = prints(&lines);
    results.sort_unstable();
    assert_eq!(
        results,
        ["high\t0\tfalse\t3", "low\ttrue\t0\t0"],
        "900 still runs, -5 is killed at once: {lines:?}"
    );
    let mut clamps: Vec<&str> = bare_lines(&lines)
        .into_iter()
        .filter(|line| line.starts_with("spawn: "))
        .collect();
    clamps.sort_unstable();
    assert_eq!(
        clamps,
        [
            "spawn: timeout -5 is outside 0 to 600 seconds, 0 used",
            "spawn: timeout 900 is outside 0 to 600 seconds, 600 used",
        ],
        "one line a clamp, naming the value used: {lines:?}"
    );
}

#[cfg(unix)]
#[test]
fn a_timed_out_jobs_children_end_with_it() {
    // Criterion 7, the Unix kill: the command's children end with it.
    // The two sleeps hold the job's pipes open, so the streams read to
    // their end only once the whole group is gone: a kill of the child
    // alone would keep `run_job` reading until the sleeps end, at
    // five seconds.
    let (events, drained) = mpsc::channel();
    let before = Instant::now();
    let result = run_job(
        11,
        JOB_SHELL.0,
        &[JOB_SHELL.1],
        "sleep 5 & sleep 5 & wait",
        Duration::from_secs(1),
        &events,
        &JobRegistry::default(),
    );
    assert!(result.timed_out, "{result:?}");
    assert_eq!(result.exit_code, -1, "{result:?}");
    let elapsed = before.elapsed();
    assert!(
        elapsed < Duration::from_secs(3),
        "the children outlived the kill: {elapsed:?}"
    );
    assert!(
        drained
            .try_iter()
            .all(|event| !matches!(event, HostEvent::Log(_))),
        "a timed-out job costs no line: {:?}",
        drained.try_iter().count()
    );
}

/// Emit `event` for `tab`, the engine events' payload shape: the
/// dispatch a job's `spawn` reads its tab from.
fn emit_tab(host: &LuaHost, event: &str, tab: u32) {
    host.send(HostCommand::Emit {
        event: event.to_owned(),
        payload: serde_json::json!({ "tab": tab }),
    });
}

/// Two plugins that each start a job on `go` and each print on `done`.
fn two_job_plugins(dir: &TempDir) {
    for name in ["a", "b"] {
        script(
            dir,
            &format!("{name}.lua"),
            &format!(
                "{PORT}\n\
                 d.on('go', function() d.spawn('echo hi', {{ event = 'done' }}) end)\n\
                 d.on('done', function() print('{name}', 'done') end)"
            ),
        );
    }
}

/// The lines up to the first one matching `wanted`, then what follows
/// before the host goes quiet: a dispatch's later prints land with the
/// first, and a handler that must not run would print after it.
fn logs_through(host: &LuaHost, wanted: &str) -> Vec<String> {
    let mut lines = logs_until(host, |line| line.contains(wanted), LONG_WAIT);
    lines.extend(logs_until_quiet(host));
    lines
}

#[test]
fn a_job_started_in_a_scoped_dispatch_delivers_under_that_tabs_scope() {
    // Criterion 5: a job started by a handler running under a scoped
    // dispatch of tab 7 delivers under that tab's scope. Tab 7 is
    // scoped to `a` alone, so `go` reaches a's handler alone and the
    // result reaches a's alone: `b`'s handler for the same event never
    // runs.
    let dir = TempDir::new("job-scope");
    two_job_plugins(&dir);
    let host = LuaHost::new(&dir.0);
    scope(&host, 7, &["a"]);
    emit_tab(&host, "go", 7);
    let lines = logs_through(&host, "done");
    assert_eq!(
        prints(&lines),
        ["a\tdone"],
        "the result stays under tab 7's scope: {lines:?}"
    );
}

#[test]
fn a_job_started_with_no_tab_delivers_on_the_bus() {
    // Criterion 5, the control: a `spawn` from a dispatch with no ctx
    // tab delivers on the bus, so both plugins' handlers print, in
    // registration order. Only `a` starts a job, so one result lands.
    let dir = TempDir::new("job-bus");
    script(
        &dir,
        "a.lua",
        &format!(
            "{PORT}\n\
             d.on('go', function() d.spawn('echo hi', {{ event = 'done' }}) end)\n\
             d.on('done', function() print('a', 'done') end)"
        ),
    );
    script(
        &dir,
        "b.lua",
        &format!("{PORT}\nd.on('done', function() print('b', 'done') end)"),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "go");
    let lines = logs_through(&host, "done");
    assert_eq!(prints(&lines), ["a\tdone", "b\tdone"], "the bus: {lines:?}");
}

#[test]
fn a_scripted_emit_of_the_jobs_event_name_stays_an_ordinary_bus_emit() {
    // Criterion 6: nothing reserves the event name. A scripted emit of
    // the name a result would arrive under is an ordinary bus emit: both
    // handlers run, with no translation and no extra line. One
    // unrelated emit wakes the host, whose first load runs the three
    // scripts in dir order: `a` and `b` register, `c` emits.
    let dir = TempDir::new("job-name");
    for name in ["a", "b"] {
        script(
            &dir,
            &format!("{name}.lua"),
            &format!(
                "{PORT}\n\
                 d.on('done', function(p) print('{name}', p.where) end)"
            ),
        );
    }
    script(
        &dir,
        "c.lua",
        &format!("{PORT}\nd.emit('done', {{ where = 'scripted' }})"),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "unrelated");
    let events = events_until_quiet(&host);
    let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    assert_eq!(
        prints(&lines),
        ["a\tscripted", "b\tscripted"],
        "the scripted emit dispatches over the bus: {lines:?}"
    );
    assert!(
        !lines.iter().any(|line| bare(line).contains("done")),
        "no line of the host's names the event: {lines:?}"
    );
}

#[test]
fn a_slow_result_handler_runs_under_the_usual_bounds() {
    // Criterion 9: the result's dispatch is a dispatch like any other.
    // A handler that runs past the soft bound costs exactly the stale
    // line, no hard cap, and the host moves on. The handler sleeps
    // wall-clock time (os.clock counts the whole process's CPU, which
    // the parallel suite's other threads advance), then spins a few
    // instructions so the debug hook gets its look past the bound.
    let dir = TempDir::new("job-slow-handler");
    script(
        &dir,
        "worker.lua",
        &format!(
            "{PORT}\n\
             d.on('go', function() d.spawn('echo hi', {{ event = 'done' }}) end)\n\
             d.on('done', function()\n\
               io.popen('sleep 0.2'):close()\n\
               local i = 0\n\
               while i < 200000 do i = i + 1 end\n\
               print('slow', 'finished')\n\
             end)\n\
             d.on('after', function() print('after', 'ok') end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "go");
    let lines = logs_until(&host, |line| line.contains("finished"), LONG_WAIT);
    let bare = bare_lines(&lines);
    let stale: Vec<&str> = bare
        .iter()
        .filter(|line| line.contains("going stale"))
        .copied()
        .collect();
    assert_eq!(
        stale,
        ["a handler for 'done' ran past the soft bound (100ms), going stale"],
        "the slow result handler costs exactly the stale line: {bare:?}"
    );
    assert!(
        !bare.iter().any(|line| line.contains("hard cap")),
        "a slow handler trips no hard cap: {bare:?}"
    );
    emit(&host, "after");
    let after = logs_until(&host, |line| line.contains("after\tok"), LONG_WAIT);
    assert!(
        after
            .iter()
            .any(|line| line.ends_with("dropterm: plugins: after\tok")),
        "the host moves on: {after:?}"
    );
}

/// A plugin that starts `sleep 1` on `go`, prints the id it was given,
/// and prints `generation` when the result arrives.
fn job_script(generation: &str) -> String {
    format!(
        "{PORT}\n\
         d.on('go', function() print('started', d.spawn('sleep 1', {{ event = 'done' }})) end)\n\
         d.on('done', function() print('result', '{generation}') end)"
    )
}

#[test]
fn a_reload_while_a_job_runs_still_delivers_to_the_reloaded_handlers() {
    // Criterion 8: a job is the host's, not the interpreter's. While
    // `sleep 1` runs the script is rewritten and the host reloads: the
    // reload's lines land, the interpreter is recreated whole, and the
    // result then arrives to the reloaded generation's handler, printed
    // exactly once. The first generation's registration died with it,
    // so `one` never prints.
    let dir = TempDir::new("job-reload");
    script(&dir, "worker.lua", &job_script("one"));
    let host = LuaHost::new(&dir.0);
    emit(&host, "go");
    let mut lines = logs_until(&host, |line| line.contains("started\t"), LONG_WAIT);
    script(&dir, "worker.lua", &job_script("two"));
    host.send(HostCommand::Reload);
    lines.extend(logs_through(&host, "result\t"));
    assert_eq!(
        prints(&lines),
        ["started\t1", "result\ttwo"],
        "the reloaded generation's handler prints, once: {lines:?}"
    );
    assert_eq!(
        lines
            .iter()
            .filter(|line| bare(line) == "loaded worker")
            .count(),
        2,
        "the reload's lines land, one load a generation: {lines:?}"
    );
}

/// How many jobs the registry holds.
fn running_jobs(registry: &JobRegistry) -> usize {
    lock_registry(registry).running.len()
}

#[test]
fn the_shutdown_kill_ends_a_running_jobs_process_group() {
    // Criterion 8: the app's exit kills running jobs. The registry holds
    // each job's own child; the shutdown kill ends every entry still
    // standing, the whole process group on Unix, and empties the
    // registry. The fixture's two background sleeps hold the job's pipes
    // open, so the readers finish only once the group is gone: a kill of
    // the child alone would keep them reading for the sleeps' five
    // seconds. The same test reads the other rule: a job that ended by
    // its timeout leaves nothing registered.
    let (events, drained) = mpsc::channel();
    let registry = JobRegistry::default();
    let started = spawn_job(JOB_SHELL.0, &[JOB_SHELL.1], "sleep 5 & sleep 5 & wait")
        .expect("the shell starts");
    register_job(&registry, 5, &started.child);
    assert_eq!(
        running_jobs(&registry),
        1,
        "the running job stands registered"
    );
    let before = Instant::now();
    let ended = end_running_jobs(&registry);
    assert_eq!(ended, 1, "the end answers how many jobs it ended");
    assert_eq!(running_jobs(&registry), 0, "the kill empties the registry");
    let reaped = lock_child(&started.child).wait();
    let text = stream_text(started.stdout);
    let _ = stream_text(started.stderr);
    assert!(text.is_empty(), "the sleeps wrote nothing: {text:?}");
    assert!(
        reaped.is_ok(),
        "the child is reaped after the kill: {reaped:?}"
    );
    assert!(
        before.elapsed() < Duration::from_secs(3),
        "the group ended well inside its own five seconds: {:?}",
        before.elapsed()
    );
    let lines: Vec<String> = drained
        .try_iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line),
            _ => None,
        })
        .collect();
    assert!(
        lines.is_empty(),
        "the end costs no line itself: the line is its caller's: {lines:?}"
    );
    assert_eq!(
        job_shutdown_line(ended),
        "job shutdown: 1 running job ended",
        "one summary line for the lot, in the host's words"
    );

    // A registry that has ended takes no job again (the rule
    // `a_job_entering_an_ended_registry_is_killed_as_it_enters` pins), so
    // the timeout's job runs on a fresh one.
    let registry = JobRegistry::default();
    let result = run_job(
        6,
        JOB_SHELL.0,
        &[JOB_SHELL.1],
        "sleep 5",
        Duration::from_secs(1),
        &events,
        &registry,
    );
    assert!(result.timed_out, "{result:?}");
    assert_eq!(
        running_jobs(&registry),
        0,
        "the timeout kill removes its job's entry"
    );
}

/// Wait for a started job's command to end and be reaped, asking the
/// child the way its runner does, and answer its status: a reaped status
/// is the one `try_wait` hands back from then on, so the runner's own
/// next question reads the same one. `None` after three seconds, long
/// against a kill that needs none and short against the `sleep 5` the
/// pins start.
fn ended_status(child: &Arc<Mutex<Child>>) -> Option<ExitStatus> {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let Ok(Some(status)) = lock_child(child).try_wait() {
            return Some(status);
        }
        let remaining = deadline.checked_duration_since(Instant::now())?;
        thread::sleep(remaining.min(Duration::from_millis(10)));
    }
}

/// The child of the one job the registry holds, waiting for the runner
/// to enter the job: a `spawn` answers before its shell starts.
fn registered_child(registry: &JobRegistry) -> Arc<Mutex<Child>> {
    let deadline = Instant::now() + LONG_WAIT;
    loop {
        {
            let list = lock_registry(registry);
            if let Some(job) = list.running.first() {
                return Arc::clone(&job.child);
            }
        }
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            panic!("no job entered the registry");
        };
        thread::sleep(remaining.min(Duration::from_millis(5)));
    }
}

#[test]
fn the_hosts_drop_ends_its_running_jobs() {
    // Criterion 8, the app's exit (the owner's ruling of 2026-12-08): the
    // host owns the registry from its construction, and its drop ends what
    // still runs, best effort and without a wait. A real `sleep 5` stands
    // when the host is dropped: the registry is empty at once, the command
    // is reaped well inside its own five seconds, and no result reaches a
    // handler afterwards, whose mark would land in a file of its own.
    let dir = TempDir::new("job-drop");
    let mark = dir.join("landed");
    let mark_text = mark.to_string_lossy();
    script(
        &dir,
        "worker.lua",
        &format!(
            "{PORT}\n\
             d.on('go', function() print('started', d.spawn('sleep 5', {{ event = 'done' }})) end)\n\
             d.on('done', function()\n\
               local f = assert(io.open([[{mark_text}]], 'a'))\n\
               f:write('result\\n')\n\
               f:close()\n\
             end)"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "go");
    let lines = logs_until(&host, |line| line.contains("started\t"), LONG_WAIT);
    assert_eq!(
        prints(&lines),
        ["started\t1"],
        "the job stands started: {lines:?}"
    );
    let registry = Arc::clone(&host.jobs);
    let child = registered_child(&registry);
    drop(host);
    assert_eq!(running_jobs(&registry), 0, "the drop empties the registry");
    let status =
        ended_status(&child).expect("the command is reaped inside three seconds of its five");
    assert!(!status.success(), "killed, not finished: {status}");
    // The worker builds its result once the readers end, right after the
    // reap, and would post it at once. A second is far past that.
    thread::sleep(Duration::from_secs(1));
    assert!(!mark.exists(), "no result reaches a handler after the end");
}

#[test]
fn a_job_entering_an_ended_registry_is_killed_as_it_enters() {
    // Criterion 8, the end's reach (the owner's ruling of 2026-12-08). An
    // end closes the registry. A job whose start only raced the end, its
    // worker between the shell's start and its entry, is killed as it
    // enters and never stands. The end answers how many jobs it ended.
    let registry = JobRegistry::default();
    assert_eq!(
        end_running_jobs(&registry),
        0,
        "an empty registry ends nothing"
    );
    let started = spawn_job(JOB_SHELL.0, &[JOB_SHELL.1], "sleep 5").expect("the shell starts");
    register_job(&registry, 9, &started.child);
    assert_eq!(
        running_jobs(&registry),
        0,
        "the job never stands in an ended registry"
    );
    let status =
        ended_status(&started.child).expect("the job is reaped inside three seconds of its five");
    assert!(!status.success(), "killed, not finished: {status}");
}

#[test]
fn a_job_ending_after_the_end_posts_no_result() {
    // Criterion 8, the end's reach. After an end a job's result has no
    // reader worth waking: the host's owner is gone, and a handler woken
    // to it could only spawn again into the same end, a loop nothing
    // would stop, since the thread that serves commands outlives its
    // owner. Through the job table's own `start`, on an ended registry:
    // `echo hi` needs no kill to end, the command inlet stays empty past
    // the moment its result would have posted, and the kill at entry, no
    // event of the job's own, costs no line.
    let (inlet, commands) = mpsc::channel();
    let (events, drained) = mpsc::channel();
    let registry = JobRegistry::default();
    assert_eq!(end_running_jobs(&registry), 0);
    let mut jobs = JobTable::new(inlet, events, Arc::clone(&registry));
    assert_eq!(
        jobs.start("echo hi".to_owned(), "done".to_owned(), None, None),
        Some(1),
        "the call still answers an id: nothing refused it at the table"
    );
    match commands.recv_timeout(Duration::from_secs(1)) {
        Err(RecvTimeoutError::Timeout) => {}
        Err(RecvTimeoutError::Disconnected) => panic!("the table dropped its inlet"),
        Ok(HostCommand::JobDone { event, result, .. }) => {
            panic!("a result was posted after the end: {event} {result:?}")
        }
        Ok(_) => panic!("something other than a result was posted"),
    }
    assert_eq!(
        running_jobs(&registry),
        0,
        "nothing stands in an ended registry"
    );
    let lines: Vec<String> = drained
        .try_iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(line),
            _ => None,
        })
        .collect();
    assert!(
        lines.is_empty(),
        "the kill at entry costs no line: {lines:?}"
    );
}

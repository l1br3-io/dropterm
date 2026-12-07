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

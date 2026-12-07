use super::*;
// --- the clipboard verbs: `read` and `write` over the transport
// seam (clipboard-verb spec, CB1 and CB2) ---

/// The clipboard transport's test double: every write it
/// received, as the text and the `primary` flag, every read, as
/// the flag it asked for, and the one answer each kind gives. The
/// shell that runs the suite can sit in a live compositor
/// session, where the real transport would replace or read the
/// owner's clipboard, so an admitted shape runs over nothing but
/// this.
struct ClipboardRecorder {
    calls: RefCell<Vec<(String, bool)>>,
    answer: Result<(), ClipboardRefusal>,
    reads: RefCell<Vec<bool>>,
    read_answer: Result<Option<String>, ClipboardRefusal>,
}

impl ClipboardRecorder {
    /// A recorder that answers every write with `answer`.
    fn answering(answer: Result<(), ClipboardRefusal>) -> Self {
        Self {
            calls: RefCell::default(),
            answer,
            reads: RefCell::default(),
            read_answer: Ok(None),
        }
    }

    /// A recorder that answers every read with `answer`.
    fn reading(read_answer: Result<Option<String>, ClipboardRefusal>) -> Self {
        Self {
            calls: RefCell::default(),
            answer: Ok(()),
            reads: RefCell::default(),
            read_answer,
        }
    }
}

impl ClipboardTransport for ClipboardRecorder {
    fn write(&self, text: &str, primary: bool) -> Result<(), ClipboardRefusal> {
        self.calls.borrow_mut().push((text.to_owned(), primary));
        self.answer.clone()
    }

    fn read(&self, primary: bool) -> Result<Option<String>, ClipboardRefusal> {
        self.reads.borrow_mut().push(primary);
        self.read_answer.clone()
    }
}

/// A bare interpreter whose `require('dropterm')` carries the
/// clipboard table alone, over `recorder`, with `print` reaching
/// the returned channel as the host's does. No host thread stands
/// behind it: a call and its line land before the chunk returns.
fn clipboard_lua(recorder: Rc<dyn ClipboardTransport>) -> (Lua, Receiver<HostEvent>) {
    let lua = Lua::new();
    let (tx, rx) = mpsc::channel();
    let module = lua.create_table().expect("create the module table");
    let clipboard = install_clipboard(&lua, &tx, recorder).expect("install the clipboard table");
    module
        .set("clipboard", clipboard)
        .expect("set the clipboard table");
    let loaded: Table = lua
        .load("return package.loaded")
        .eval()
        .expect("package.loaded is a table");
    loaded.set("dropterm", module).expect("preload the module");
    install_print(&lua, &tx).expect("install print");
    (lua, rx)
}

/// Run `chunk` over `transport`: every line the chunk made the
/// port log or print, in order and without the host's prefix. A
/// raise ends the chunk and fails here, so a line the chunk
/// prints after a call shows it ran on past that call.
fn clipboard_lines(transport: Rc<dyn ClipboardTransport>, chunk: &str) -> Vec<String> {
    let (lua, lines) = clipboard_lua(transport);
    lua.load(chunk).exec().expect("the chunk runs to its end");
    lines
        .try_iter()
        .filter_map(|event| match event {
            HostEvent::Log(line) => Some(bare(&line).to_owned()),
            _ => None,
        })
        .collect()
}

/// Run `chunk` over a recorder that answers `answer` to every
/// write: the lines, then the recorder's calls.
fn clipboard_chunk(
    answer: Result<(), ClipboardRefusal>,
    chunk: &str,
) -> (Vec<String>, Vec<(String, bool)>) {
    let recorder = Rc::new(ClipboardRecorder::answering(answer));
    let transport: Rc<dyn ClipboardTransport> = recorder.clone();
    (
        clipboard_lines(transport, chunk),
        recorder.calls.borrow().clone(),
    )
}

/// Run `chunk` over a recorder that answers `answer` to every
/// read: the lines, then the `primary` flag each read asked for.
fn clipboard_read_chunk(
    answer: Result<Option<String>, ClipboardRefusal>,
    chunk: &str,
) -> (Vec<String>, Vec<bool>) {
    let recorder = Rc::new(ClipboardRecorder::reading(answer));
    let transport: Rc<dyn ClipboardTransport> = recorder.clone();
    (
        clipboard_lines(transport, chunk),
        recorder.reads.borrow().clone(),
    )
}

#[test]
fn clipboard_write_hands_the_transport_its_text_and_flag_and_answers_true() {
    let (lines, calls) = clipboard_chunk(
        Ok(()),
        &format!(
            "{PORT}\n\
                 print('regular', d.clipboard.write('abc'))\n\
                 print('primary', d.clipboard.write('x', {{ primary = true }}))\n\
                 print('explicit off', d.clipboard.write('y', {{ primary = false }}))"
        ),
    );
    assert_eq!(
        calls,
        [
            ("abc".to_owned(), false),
            ("x".to_owned(), true),
            ("y".to_owned(), false),
        ],
        "each write hands the transport its text and the flag its options pick"
    );
    assert_eq!(
        lines,
        ["regular\ttrue", "primary\ttrue", "explicit off\ttrue"],
        "a landed write answers true and logs nothing: {lines:?}"
    );
}

#[test]
fn the_empty_clipboard_write_is_a_write_of_the_empty_string() {
    let (lines, calls) = clipboard_chunk(
        Ok(()),
        &format!("{PORT}\nprint('empty', d.clipboard.write(''))"),
    );
    assert_eq!(calls, [(String::new(), false)]);
    assert_eq!(lines, ["empty\ttrue"], "{lines:?}");
}

#[test]
fn a_wrong_clipboard_write_text_costs_one_line_false_and_no_transport_call() {
    let (lines, calls) = clipboard_chunk(
        Ok(()),
        &format!(
            "{PORT}\n\
                 print('none', d.clipboard.write())\n\
                 print('nil', d.clipboard.write(nil))\n\
                 print('integer', d.clipboard.write(7))\n\
                 print('table', d.clipboard.write({{}}))\n\
                 print('boolean', d.clipboard.write(true))\n\
                 print('function', d.clipboard.write(print))\n\
                 print('bytes', d.clipboard.write('\\xff'))\n\
                 print('after', 'ran on')"
        ),
    );
    let rejected = "clipboard write rejected: the text";
    assert_eq!(
        lines,
        [
            format!("{rejected} is of type nil, not string"),
            "none\tfalse".to_owned(),
            format!("{rejected} is of type nil, not string"),
            "nil\tfalse".to_owned(),
            format!("{rejected} is of type integer, not string"),
            "integer\tfalse".to_owned(),
            format!("{rejected} is of type table, not string"),
            "table\tfalse".to_owned(),
            format!("{rejected} is of type boolean, not string"),
            "boolean\tfalse".to_owned(),
            format!("{rejected} is of type function, not string"),
            "function\tfalse".to_owned(),
            format!("{rejected} is not UTF-8 text"),
            "bytes\tfalse".to_owned(),
            "after\tran on".to_owned(),
        ],
        "one line per wrong shape, then the chunk's own next line: {lines:?}"
    );
    assert!(
        calls.is_empty(),
        "no wrong shape reaches the transport: {calls:?}"
    );
}

#[test]
fn a_wrong_clipboard_write_options_table_costs_one_line_false_and_no_transport_call() {
    let (lines, calls) = clipboard_chunk(
        Ok(()),
        &format!(
            "{PORT}\n\
                 print('string options', d.clipboard.write('x', 'regular'))\n\
                 print('boolean options', d.clipboard.write('x', true))\n\
                 print('integer key', d.clipboard.write('x', {{ [1] = 'y' }}))\n\
                 print('unknown option', d.clipboard.write('x', {{ regular = true }}))\n\
                 print('string primary', d.clipboard.write('x', {{ primary = 'yes' }}))\n\
                 print('integer primary', d.clipboard.write('x', {{ primary = 1 }}))\n\
                 print('table primary', d.clipboard.write('x', {{ primary = {{}} }}))\n\
                 print('after', 'ran on')"
        ),
    );
    let rejected = "clipboard write rejected: ";
    assert_eq!(
        lines,
        [
            format!("{rejected}the options are a string, not a table"),
            "string options\tfalse".to_owned(),
            format!("{rejected}the options are a boolean, not a table"),
            "boolean options\tfalse".to_owned(),
            format!("{rejected}an option key is of type integer, not string"),
            "integer key\tfalse".to_owned(),
            format!("{rejected}unknown option 'regular' (primary)"),
            "unknown option\tfalse".to_owned(),
            format!("{rejected}primary is of type string, not boolean"),
            "string primary\tfalse".to_owned(),
            format!("{rejected}primary is of type integer, not boolean"),
            "integer primary\tfalse".to_owned(),
            format!("{rejected}primary is of type table, not boolean"),
            "table primary\tfalse".to_owned(),
            "after\tran on".to_owned(),
        ],
        "one line per bad options table, then the chunk's own next line: {lines:?}"
    );
    assert!(
        calls.is_empty(),
        "no bad options table reaches the transport: {calls:?}"
    );
}

#[test]
fn a_clipboard_write_at_the_cap_reaches_the_transport_and_one_byte_more_is_refused() {
    let (lines, calls) = clipboard_chunk(
        Ok(()),
        &format!(
            "{PORT}\n\
                 local at = string.rep('a', {CLIPBOARD_CAP})\n\
                 print('at', d.clipboard.write(at))\n\
                 print('over', d.clipboard.write(at .. 'a'))"
        ),
    );
    assert_eq!(
        calls,
        [("a".repeat(CLIPBOARD_CAP), false)],
        "the write at the cap reaches the transport whole; the one past it never does"
    );
    assert_eq!(
        lines,
        [
            "at\ttrue",
            "clipboard write refused: 1048577 bytes is over the 1048576-byte clipboard cap",
            "over\tfalse",
        ],
        "{lines:?}"
    );
}

#[test]
fn a_clipboard_write_the_transport_refuses_answers_false_at_one_failed_line() {
    let (lines, calls) = clipboard_chunk(
        Err(ClipboardRefusal::Unavailable(
            "The compositor does not support primary selection".to_owned(),
        )),
        &format!(
            "{PORT}\n\
                 print('after', d.clipboard.write('x', {{ primary = true }}))"
        ),
    );
    assert_eq!(calls, [("x".to_owned(), true)]);
    assert_eq!(
        lines,
        [
            "clipboard write failed: The compositor does not support primary selection",
            "after\tfalse",
        ],
        "{lines:?}"
    );
}

#[test]
fn clipboard_read_asks_the_transport_for_its_clipboard_and_returns_its_text() {
    let (lines, reads) = clipboard_read_chunk(
        Ok(Some("hello".to_owned())),
        &format!(
            "{PORT}\n\
                 local text = d.clipboard.read()\n\
                 print('bare', text, type(text), #text)\n\
                 print('empty options', d.clipboard.read({{}}))\n\
                 print('nil options', d.clipboard.read(nil))\n\
                 print('primary', d.clipboard.read({{ primary = true }}))"
        ),
    );
    assert_eq!(
        reads,
        [false, false, false, true],
        "each read asks for the clipboard its options pick"
    );
    assert_eq!(
        lines,
        [
            "bare\thello\tstring\t5",
            "empty options\thello",
            "nil options\thello",
            "primary\thello",
        ],
        "the text comes back as a Lua string, and a good read logs nothing: {lines:?}"
    );
}

#[test]
fn a_clipboard_read_of_no_text_answers_nil() {
    let (lines, reads) = clipboard_read_chunk(
        Ok(None),
        &format!(
            "{PORT}\n\
                 print('none', d.clipboard.read(), type(d.clipboard.read()))"
        ),
    );
    assert_eq!(reads, [false, false]);
    assert_eq!(lines, ["none\tnil\tnil"], "{lines:?}");
}

#[test]
fn an_empty_clipboard_offer_reads_as_the_empty_string_not_nil() {
    let (lines, reads) = clipboard_read_chunk(
        Ok(Some(String::new())),
        &format!(
            "{PORT}\n\
                 local text = d.clipboard.read()\n\
                 print('empty', text, type(text), #text)"
        ),
    );
    assert_eq!(reads, [false]);
    assert_eq!(lines, ["empty\t\tstring\t0"], "{lines:?}");
}

#[test]
fn a_wrong_clipboard_read_options_table_costs_one_line_nil_and_no_transport_call() {
    let (lines, reads) = clipboard_read_chunk(
        Ok(Some("hello".to_owned())),
        &format!(
            "{PORT}\n\
                 print('string', d.clipboard.read('regular'))\n\
                 print('boolean', d.clipboard.read(true))\n\
                 print('integer', d.clipboard.read(7))\n\
                 print('integer key', d.clipboard.read({{ [1] = 'y' }}))\n\
                 print('unknown option', d.clipboard.read({{ regular = true }}))\n\
                 print('string primary', d.clipboard.read({{ primary = 'yes' }}))\n\
                 print('integer primary', d.clipboard.read({{ primary = 1 }}))\n\
                 print('table primary', d.clipboard.read({{ primary = {{}} }}))\n\
                 print('after', 'ran on')"
        ),
    );
    let rejected = "clipboard read rejected: ";
    assert_eq!(
        lines,
        [
            format!("{rejected}the options are a string, not a table"),
            "string\tnil".to_owned(),
            format!("{rejected}the options are a boolean, not a table"),
            "boolean\tnil".to_owned(),
            format!("{rejected}the options are a integer, not a table"),
            "integer\tnil".to_owned(),
            format!("{rejected}an option key is of type integer, not string"),
            "integer key\tnil".to_owned(),
            format!("{rejected}unknown option 'regular' (primary)"),
            "unknown option\tnil".to_owned(),
            format!("{rejected}primary is of type string, not boolean"),
            "string primary\tnil".to_owned(),
            format!("{rejected}primary is of type integer, not boolean"),
            "integer primary\tnil".to_owned(),
            format!("{rejected}primary is of type table, not boolean"),
            "table primary\tnil".to_owned(),
            "after\tran on".to_owned(),
        ],
        "one line per bad options table, then the chunk's own next line: {lines:?}"
    );
    assert!(
        reads.is_empty(),
        "no bad options table reaches the transport: {reads:?}"
    );
}

#[test]
fn a_clipboard_read_the_transport_refuses_answers_nil_at_its_one_line() {
    for (answer, line) in [
        (
            Err(ClipboardRefusal::OfferOverCap),
            "clipboard read refused: the offer is over the 1048576-byte clipboard cap",
        ),
        (
            Err(ClipboardRefusal::NotUtf8),
            "clipboard read failed: the offer is not UTF-8 text",
        ),
        (
            Err(ClipboardRefusal::Unavailable(
                "The compositor does not support primary selection".to_owned(),
            )),
            "clipboard read failed: The compositor does not support primary selection",
        ),
    ] {
        let (lines, reads) = clipboard_read_chunk(
            answer,
            &format!(
                "{PORT}\n\
                     print('after', d.clipboard.read({{ primary = true }}))"
            ),
        );
        assert_eq!(reads, [true], "{line}");
        assert_eq!(lines, [line.to_owned(), "after\tnil".to_owned()], "{line}");
    }
}

/// The docs' Clipboard example, lifted from docs/docs/plugin-state.md: the
/// first fenced Lua block of its Clipboard section, so the pin runs
/// what the docs teach and not a copy that could drift.
fn docs_clipboard_example() -> &'static str {
    let docs = include_str!("../../../../../docs/docs/plugin-state.md");
    let (_, rest) = docs
        .split_once("\n## Clipboard\n")
        .expect("the docs carry the Clipboard section");
    let (_, block) = rest
        .split_once("```lua\n")
        .expect("the section opens with its example");
    block
        .split_once("```")
        .expect("the example's fence closes")
        .0
        .trim_end()
}

/// A `command` stand-in for a bare interpreter: it runs the
/// handler at once, where the host's registers it for a later run.
const COMMAND_STUB: &str = "local dropterm = require('dropterm')\ndropterm.command = function(_, _, handler) handler() end";

#[test]
fn the_docs_clipboard_example_runs_as_written() {
    let recorder = Rc::new(ClipboardRecorder::reading(Ok(Some("hello".to_owned()))));
    let transport: Rc<dyn ClipboardTransport> = recorder.clone();
    let lines = clipboard_lines(
        transport,
        &format!("{COMMAND_STUB}\n{}", docs_clipboard_example()),
    );
    assert_eq!(
        *recorder.reads.borrow(),
        [false, true],
        "the example reads the clipboard, then the primary selection"
    );
    assert_eq!(
        *recorder.calls.borrow(),
        [("HELLO".to_owned(), false), ("chosen".to_owned(), true)],
        "the example writes the upper-cased text, then its choice to the primary selection"
    );
    assert!(
        lines.is_empty(),
        "the example's good calls log nothing: {lines:?}"
    );
}

/// Through the real host the port's table carries `clipboard`,
/// and the table its two verbs. The pin calls no verb: the live
/// transport stands behind it, in a session that may be the
/// owner's own.
#[test]
fn the_port_carries_the_clipboard_table_and_its_two_verbs() {
    let dir = TempDir::new("clipboard-port");
    script(
        &dir,
        "keys.lua",
        &format!(
            "{PORT}\n\
                 local keys = {{}}\n\
                 for key in pairs(d) do keys[#keys + 1] = key end\n\
                 table.sort(keys)\n\
                 print('port', table.concat(keys, ' '))\n\
                 local verbs = {{}}\n\
                 for key in pairs(d.clipboard) do verbs[#verbs + 1] = key end\n\
                 table.sort(verbs)\n\
                 print('clipboard', table.concat(verbs, ' '))"
        ),
    );
    let host = LuaHost::new(&dir.0);
    emit(&host, "wake");
    let events = events_until_quiet(&host);
    let lines: Vec<String> = log_lines(&events).into_iter().cloned().collect();
    assert_eq!(
            prints(&lines),
            [
                "port\tclipboard command dialog emit hide on open_url output panel_view panels progress run send_text spawn state status_segment styles tab_chips tab_rows tab_title tabs".to_owned(),
                "clipboard\tread write".to_owned(),
            ],
            "every shipped entry and `clipboard`, and no other; the table's two verbs: {events:?}"
        );
}

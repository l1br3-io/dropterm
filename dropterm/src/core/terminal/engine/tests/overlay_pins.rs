use super::*;
// --- the recording recipe the overlay pins ride ---

#[test]
fn a_process_group_switch_alone_is_not_a_foreign_image() {
    // The interrupt precondition, pinned against the kernel: a job
    // that still runs the shell's own image (here a subshell waiting
    // on a builtin) holds the tty foreground, so the bare check
    // reads it, and yet no foreign image leads: the leader's comm is
    // the shell's own. That is the forked child's state in the
    // window before its exec, the state a `^C` is lost in; the
    // stage's wait must not settle on it.
    let mut terminal = autosuggest_terminal();

    terminal.input_no_scroll(b"( read x )\r".to_vec());
    poll_update_until(
        &mut terminal,
        Terminal::foreground_child_running,
        "the subshell takes the foreground",
    );

    let shell_pid = terminal.shell_pid.expect("the live pty records its shell");
    let shell_image = super::read_comm(i32::try_from(shell_pid).expect("a pid fits c_int"));
    assert_eq!(
        terminal.foreground_process_name(),
        shell_image,
        "the pin's own stage: the foreground leader is the shell's image"
    );
    assert!(
        !a_foreign_image_holds_the_foreground(&terminal),
        "a group switch alone never reads as a foreign image"
    );

    terminal.input_no_scroll(&b"\n"[..]);
    poll_update_until(
        &mut terminal,
        |t| !t.foreground_child_running(),
        "the subshell exits and the shell takes the foreground back",
    );
}

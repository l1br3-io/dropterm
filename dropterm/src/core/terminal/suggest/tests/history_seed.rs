use super::*;
// --- the history seed (history-seed) ---

#[test]
fn only_the_persistent_shells_map_a_history_file() {
    // The spawn truth arrives basename-shaped: the three Linux
    // shells with a standard persistent file and PowerShell's two
    // names with PSReadLine's file seed; the rest — the allowlist's
    // sh family included, the Windows shells that start without the
    // extras, plus non-shells — stay scrape-only.
    assert_eq!(
        shell_history_file("/bin/bash").as_deref(),
        Some(std::path::Path::new(".bash_history"))
    );
    assert_eq!(
        shell_history_file("zsh").as_deref(),
        Some(std::path::Path::new(".zsh_history"))
    );
    assert_eq!(
        shell_history_file("fish").as_deref(),
        Some(std::path::Path::new(".local/share/fish/fish_history"))
    );
    assert_eq!(
        shell_history_file("pwsh").as_deref(),
        Some(std::path::Path::new(
            "Microsoft/PowerShell/PSReadLine/ConsoleHost_history.txt"
        ))
    );
    assert_eq!(
        shell_history_file("pwsh.exe").as_deref(),
        Some(std::path::Path::new(
            "Microsoft/PowerShell/PSReadLine/ConsoleHost_history.txt"
        ))
    );
    assert_eq!(
        shell_history_file("powershell").as_deref(),
        Some(std::path::Path::new(
            "Microsoft/Windows/PowerShell/PSReadLine/ConsoleHost_history.txt"
        ))
    );
    assert_eq!(
        shell_history_file("powershell.exe").as_deref(),
        Some(std::path::Path::new(
            "Microsoft/Windows/PowerShell/PSReadLine/ConsoleHost_history.txt"
        ))
    );
    for program in [
        "sh", "dash", "ksh", "csh", "tcsh", "bash.exe", "cmd.exe", "ssh", "python3", "",
    ] {
        assert_eq!(
            shell_history_file(program),
            None,
            "{program} has no default history file to read"
        );
    }
}

#[test]
fn psreadline_history_parses_plain_lines_skipping_hash_led_ones() {
    // PSReadLine's file is bash-shaped (windows-powershell, P42):
    // one command per line, `#`-led metadata (or comments) and
    // blanks never seed; the shared dedupe and the RING_CAP cap
    // stand behind it.
    assert_eq!(
        parse_shell_history(
            "pwsh.exe",
            "Get-Date\n#1690000000\nGet-Location\n\n   \nGet-ChildItem\n",
        ),
        ["Get-Date", "Get-Location", "Get-ChildItem"]
    );
    let many: Vec<String> = (0..=RING_CAP).map(|i| format!("cmd-{i}")).collect();
    let seeded = parse_shell_history("pwsh.exe", &many.join("\n"));
    assert_eq!(seeded.len(), RING_CAP);
    assert_eq!(seeded[0], "cmd-1", "the oldest line drops");
    assert_eq!(seeded[RING_CAP - 1], format!("cmd-{RING_CAP}"));
}

#[test]
fn bash_history_parses_plain_lines_skipping_hash_led_ones() {
    // The `#`-led lines are HISTTIMEFORMAT timestamps (or
    // comments): never commands. Blank lines never seed.
    assert_eq!(
        parse_shell_history("bash", "git status\n#1690000000\necho hi\n\n   \nls -la\n"),
        ["git status", "echo hi", "ls -la"]
    );
}

#[test]
fn zsh_history_strips_the_extended_metadata_prefix_and_passes_plain_lines() {
    // Extended history writes `: <start>:<elapsed>;command`; a
    // plain-format file has bare lines, and a pathological
    // `: `-led command without the exact meta shape passes whole.
    assert_eq!(
        parse_shell_history(
            "zsh",
            ": 1690000000:5;git push\nls -la\n: not meta;echo hi\n"
        ),
        ["git push", "ls -la", ": not meta;echo hi"]
    );
}

#[test]
fn fish_history_takes_cmd_records_and_drops_multiline_heads() {
    // A `- cmd:` record is one command; an indented continuation
    // marks a multiline command whose head would be half a
    // command, so the whole entry is dropped. `paths:` blocks
    // never match the prefix.
    assert_eq!(
        parse_shell_history(
            "fish",
            "- cmd: git status\n  paths:\n    - foo\n- cmd: ls\n- cmd: echo done\n"
        ),
        ["ls", "echo done"]
    );
}

#[test]
fn an_unknown_shell_parses_to_nothing() {
    assert!(parse_shell_history("nu", "git status").is_empty());
    assert!(parse_shell_history("", "git status").is_empty());
}

#[test]
fn the_parse_dedupes_keeping_the_most_recent_and_caps_the_tail() {
    // A re-run command sits once, at its newest position; past
    // the cap the oldest tail drops (file order is oldest first).
    let contents = "first\nsecond\nfirst\nthird\n";
    assert_eq!(
        parse_shell_history("bash", contents),
        ["second", "first", "third"]
    );
    let many = (0..=RING_CAP)
        .map(|i| format!("cmd-{i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let seeded = parse_shell_history("bash", &many);
    assert_eq!(seeded.len(), RING_CAP);
    assert_eq!(seeded.first().map(String::as_str), Some("cmd-1"));
    assert_eq!(seeded.last().map(String::as_str), Some("cmd-256"));
}

#[test]
fn seed_history_commits_in_order_deduping_and_capping() {
    // Seeding is committing: oldest first lands newest at the
    // back, duplicates never double-seat, the cap holds.
    let mut suggest = Suggest::new();
    suggest.seed_history(["ls".to_string(), "git status".to_string(), "ls".to_string()]);
    assert_eq!(suggest.ring.len(), 2);
    assert_eq!(suggest.ring.front().map(String::as_str), Some("git status"));
    assert_eq!(suggest.ring.back().map(String::as_str), Some("ls"));
    let seeded: Vec<String> = (0..=RING_CAP).map(|i| format!("cmd-{i}")).collect();
    let mut suggest = Suggest::new();
    suggest.seed_history(seeded);
    assert_eq!(suggest.ring.len(), RING_CAP);
}

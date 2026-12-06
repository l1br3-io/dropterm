use super::*;
// --- the dropdown's WSL rows (windows-wsl, P64) ---

#[test]
fn the_wsl_rows_follow_the_shells_in_list_order() {
    // One `wsl.exe -d <name>` per distribution, after the shells, in
    // the list's own order — the pick writes the same value.
    let shells = vec!["/bin/bash".to_string(), "pwsh.exe".to_string()];
    let names = ["Ubuntu".to_string(), "Debian".to_string()];
    assert_eq!(
        with_wsl_rows(shells, &names),
        vec![
            "/bin/bash".to_string(),
            "pwsh.exe".to_string(),
            "wsl.exe -d Ubuntu".to_string(),
            "wsl.exe -d Debian".to_string(),
        ]
    );
}

#[test]
fn no_names_add_no_rows() {
    // Absent WSL is silence: the shells stand alone, no message.
    let shells = vec!["/bin/bash".to_string()];
    assert_eq!(with_wsl_rows(shells.clone(), &[]), shells);
}

#[test]
fn a_name_carrying_whitespace_lists_no_row() {
    // The value grammar spells the pair in words (`wsl.exe -d
    // <name>`), so a name with whitespace cannot round-trip a pick —
    // the dropdown never offers a row it cannot honor (the review's
    // fix; the gap rides the known-issues page).
    let shells = vec!["/bin/bash".to_string()];
    let names = ["Debian 12".to_string(), "Ubuntu".to_string()];
    assert_eq!(
        with_wsl_rows(shells.clone(), &names),
        ["/bin/bash".to_string(), "wsl.exe -d Ubuntu".to_string()]
    );
}

#[test]
fn a_distributions_label_its_name() {
    // A `wsl.exe -d <name>` value labels `WSL: <name>` — the row the
    // dropdown wrote is the row the picker names.
    assert_eq!(shell_label("wsl.exe -d Ubuntu"), "WSL: Ubuntu");
    assert_eq!(shell_label("wsl.exe -d Debian 12"), "WSL: Debian 12");
}

#[test]
fn a_bare_loaders_label_wsl() {
    // No `-d` pair, no name to show: the bare loader labels `WSL`.
    assert_eq!(shell_label("wsl.exe"), "WSL");
    assert_eq!(shell_label("wsl"), "WSL");
}

#[cfg(not(target_os = "windows"))]
#[test]
fn the_list_stays_empty_off_windows() {
    // Off Windows nothing is spawned and nothing answers: the list
    // the dropdown composes from is empty, however often the read
    // is asked for.
    crate::core::wsl::refresh_list();
    crate::core::wsl::refresh_list();
    assert!(crate::core::wsl::listed().is_empty());
}

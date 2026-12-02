//! The login entry (windows-hotkey P57): one value, `DropTerm`, under
//! the current user's Run key, running the binary `--hidden`, so the
//! program that listens for the summon key comes back after a reboot.
//! No password, no shortcut file: the entry follows the
//! `start_at_login` setting on the echo. The pure half compiles
//! everywhere and its pins run on Linux over a fake; the Windows half
//! is the only code that touches the registry.

use std::path::Path;

/// The entry's command line (windows-hotkey P57): the binary in
/// quotes — a path with spaces must survive whatever splits the
/// value into words — then the hidden switch, so sign-in starts the
/// listener with no window.
fn command_line(exe: &Path) -> String {
    format!("\"{}\" --hidden", exe.display())
}

/// The Run key as the decisions see it (windows-hotkey P57): read,
/// set, remove — injected into [`apply`], so the pins run over a
/// fake on every OS and the registry is touched only where it
/// exists.
trait RunKey {
    /// The `DropTerm` value's command line, when the entry stands.
    fn read(&self) -> std::io::Result<Option<String>>;
    /// Writes (or overwrites) the `DropTerm` value.
    fn set(&self, command_line: &str) -> std::io::Result<()>;
    /// Removes the `DropTerm` value; a remove of an absent value
    /// succeeds.
    fn remove(&self) -> std::io::Result<()>;
}

/// The entry's whole rule (windows-hotkey P57): on writes the
/// command line, off removes the value, and a remove of an absent
/// value succeeds — turning the setting off twice loses nothing.
fn apply(on: bool, exe: &Path, key: &impl RunKey) -> Result<(), String> {
    if on {
        key.set(&command_line(exe))
            .map_err(|err| format!("the login entry would not write: {err}"))
    } else {
        key.remove()
            .map_err(|err| format!("the login entry would not remove: {err}"))
    }
}

#[cfg(target_os = "windows")]
mod windows {
    //! The real registry half: `HKCU\Software\Microsoft\Windows\
    //! CurrentVersion\Run`, the current user's own hive — no
    //! password, per user only (W18).
    use std::io;

    use super::RunKey;

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    /// The value's fixed name (windows-hotkey P57): one entry, ours.
    const VALUE_NAME: &str = "DropTerm";

    pub(super) struct WindowsRunKey(winreg::RegKey);

    impl WindowsRunKey {
        pub(super) fn open() -> Result<Self, String> {
            let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
            hkcu.open_subkey_with_flags(RUN_KEY, winreg::enums::KEY_READ | winreg::enums::KEY_WRITE)
                .map(Self)
                .map_err(|err| format!("the Run key would not open: {err}"))
        }
    }

    impl RunKey for WindowsRunKey {
        fn read(&self) -> io::Result<Option<String>> {
            match self.0.get_value(VALUE_NAME) {
                Ok(line) => Ok(Some(line)),
                Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(err) => Err(err),
            }
        }

        fn set(&self, command_line: &str) -> io::Result<()> {
            self.0.set_value(VALUE_NAME, &command_line)
        }

        fn remove(&self) -> io::Result<()> {
            match self.0.delete_value(VALUE_NAME) {
                Ok(()) => Ok(()),
                // A remove of an absent value succeeds: the entry's
                // off twice loses nothing.
                Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(err) => Err(err),
            }
        }
    }
}

/// The entry the setting drives (the spec's Code style): on or off,
/// over this binary's own path. The standing command line logs
/// loudly, the walk's evidence. Windows only: where the entry
/// cannot exist, nothing here compiles.
#[cfg(target_os = "windows")]
pub(crate) fn set_start_at_login(on: bool, exe: &Path) -> Result<(), String> {
    let key = windows::WindowsRunKey::open()?;
    let outcome = apply(on, exe, &key);
    match key.read() {
        Ok(Some(line)) => println!("dropterm: login entry: {line}"),
        Ok(None) => println!("dropterm: login entry: none"),
        Err(err) => eprintln!("dropterm: the login entry would not read: {err}"),
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::path::Path;

    /// The fake: the only registry the tests touch, on every OS —
    /// the value's command line or its absence, in a cell.
    struct FakeRunKey(RefCell<Option<String>>);

    impl RunKey for FakeRunKey {
        fn read(&self) -> std::io::Result<Option<String>> {
            Ok(self.0.borrow().clone())
        }

        fn set(&self, command_line: &str) -> std::io::Result<()> {
            *self.0.borrow_mut() = Some(command_line.to_string());
            Ok(())
        }

        fn remove(&self) -> std::io::Result<()> {
            *self.0.borrow_mut() = None;
            Ok(())
        }
    }

    #[test]
    fn the_run_key_command_line_quotes_a_path_with_spaces() {
        // The entry survives the shell's own word split: the path in
        // quotes, the switch outside them.
        assert_eq!(
            command_line(Path::new(r"C:\Program Files\DropTerm\dropterm.exe")),
            r#""C:\Program Files\DropTerm\dropterm.exe" --hidden"#
        );
    }

    #[test]
    fn the_entry_is_written_when_on_and_removed_when_off() {
        // The setting's whole effect over the fake: on writes the
        // quoted command line, off removes the value, and read
        // follows both.
        let key = FakeRunKey(RefCell::new(None));
        apply(true, Path::new(r"C:\Tools\dropterm.exe"), &key).expect("the entry writes");
        assert_eq!(
            key.read().expect("the fake reads"),
            Some(r#""C:\Tools\dropterm.exe" --hidden"#.to_string()),
        );
        apply(false, Path::new(r"C:\Tools\dropterm.exe"), &key).expect("the entry removes");
        assert_eq!(key.read().expect("the fake reads"), None);
    }

    #[test]
    fn removing_an_absent_entry_succeeds() {
        // Off twice loses nothing: the remove of an absent value
        // answers Ok, the same as the real registry must.
        let key = FakeRunKey(RefCell::new(None));
        apply(false, Path::new(r"C:\Tools\dropterm.exe"), &key)
            .expect("a remove of an absent value succeeds");
        assert_eq!(key.read().expect("the fake reads"), None);
    }
}

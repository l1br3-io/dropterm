//! The login entry (windows-hotkey P57, mac-login): the one entry the
//! `start_at_login` setting drives, per OS — one value, `DropTerm`,
//! under the current user's Run key on Windows; one `LaunchAgent`
//! plist under the user's `Library/LaunchAgents` on macOS, `RunAtLoad`
//! so launchd fires it at sign-in. Either way the entry runs the binary
//! `--hidden`, so the program that listens for the summon key comes
//! back after a reboot. No password, no shortcut file: the entry
//! follows the `start_at_login` setting on the echo. The pure half
//! compiles everywhere and its pins run on Linux over a fake; each
//! OS's half is the only code that touches its own store.

use std::path::Path;

use dropterm::core::links::printable;

/// The entry's command line (windows-hotkey P57) — the display and the
/// Windows Run key's stored shape: the binary in quotes — a path with
/// spaces must survive whatever splits the value into words — then the
/// hidden switch, so sign-in starts the listener with no window.
/// `pub(crate)` for the parse pin: the entry's `argv` must parse, or
/// the entry is dead on arrival.
pub(crate) fn command_line(exe: &Path) -> String {
    format!("\"{}\" --hidden", exe.display())
}

/// The entry store as the decisions see it (windows-hotkey P57):
/// read, set, remove — injected into [`apply`], so the pins run over a
/// fake on every OS and the real stores are touched only where they
/// exist.
trait LoginEntry {
    /// The standing entry's command line, when the entry stands.
    fn read(&self) -> std::io::Result<Option<String>>;
    /// Writes (or overwrites) the entry for this binary. The store
    /// derives its own shape — the Run key's command line, the plist's
    /// argument array — from the path.
    fn set(&self, exe: &Path) -> std::io::Result<()>;
    /// Removes the entry; a remove of an absent entry succeeds.
    fn remove(&self) -> std::io::Result<()>;
}

/// The entry's whole rule (windows-hotkey P57): on writes the entry
/// for this binary, off removes it, and a remove of an absent entry
/// succeeds — turning the setting off twice loses nothing.
fn apply(on: bool, exe: &Path, entry: &impl LoginEntry) -> Result<(), String> {
    if on {
        entry
            .set(exe)
            .map_err(|err| format!("the login entry would not write: {err}"))
    } else {
        entry
            .remove()
            .map_err(|err| format!("the login entry would not remove: {err}"))
    }
}

/// The entry the setting drives (the spec's Code style): on or off,
/// over this binary's own path, then the standing command line logged
/// loudly — the walk's evidence, one voice on every OS.
#[cfg(any(target_os = "windows", target_os = "macos", test))]
fn apply_and_log(entry: &impl LoginEntry, on: bool, exe: &Path) -> Result<(), String> {
    let outcome = apply(on, exe, entry);
    match entry.read() {
        Ok(Some(line)) => println!("dropterm: login entry: {}", printable(&line)),
        Ok(None) => println!("dropterm: login entry: none"),
        Err(err) => eprintln!(
            "dropterm: the login entry would not read: {}",
            printable(&err.to_string())
        ),
    }
    outcome
}

#[cfg(target_os = "windows")]
mod windows {
    //! The real registry half: `HKCU\Software\Microsoft\Windows\
    //! CurrentVersion\Run`, the current user's own hive — no
    //! password, per user only (W18).
    use std::io;
    use std::path::Path;

    use super::{LoginEntry, command_line};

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

    impl LoginEntry for WindowsRunKey {
        fn read(&self) -> io::Result<Option<String>> {
            match self.0.get_value(VALUE_NAME) {
                Ok(line) => Ok(Some(line)),
                Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(err) => Err(err),
            }
        }

        fn set(&self, exe: &Path) -> io::Result<()> {
            self.0.set_value(VALUE_NAME, &command_line(exe))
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

#[cfg(any(target_os = "macos", all(test, unix)))]
mod macos {
    //! The real plist half (mac-login). It runs on macOS; its Unix-only
    //! pieces let its pins run on Unix test hosts (Linux) too, over a
    //! scratch root. The user's own `~/Library/LaunchAgents` — per user,
    //! no password, no admin; launchd reads it at sign-in and shows it
    //! in System Settings → General → Login Items, the user's own kill
    //! switch.
    //! The plist is a hand-written template — no plist crate — and the
    //! entry is passive: it fires at the next login, the Run key's own
    //! semantics. `open` is macOS's alone: it reads `$HOME`.
    use std::ffi::OsString;
    use std::io::{self, Read, Write};
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    use std::path::{Component, Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    use dropterm::core::links::printable;

    use super::{LoginEntry, command_line};
    use dropterm::core::APP_ID;

    /// One staged sibling per write of this process, under a name no
    /// earlier run used: a file a crashed run left is never mistaken
    /// for this one's, and so is never deleted as if it were.
    static STAGED: AtomicU64 = AtomicU64::new(0);

    /// The most of a plist `read` will read — some eighty of our own —
    /// so a link to something enormous is not read whole.
    const READ_CAP: u64 = 64 * 1024;

    pub(super) struct MacLaunchAgents {
        root: PathBuf,
    }

    impl MacLaunchAgents {
        /// The real root: the current user's own `LaunchAgents`
        /// directory. macOS only — it reads `$HOME`.
        #[cfg(target_os = "macos")]
        pub(super) fn open() -> Result<Self, String> {
            Ok(Self::with_root(launch_agents_root(std::env::var_os(
                "HOME",
            ))?))
        }

        /// The root the entry lives under: the real one on macOS, a
        /// scratch one in the tests — the only `LaunchAgents` directory
        /// the pins touch.
        pub(super) fn with_root(root: PathBuf) -> Self {
            Self { root }
        }

        fn plist_path(&self) -> PathBuf {
            self.root.join(format!("{APP_ID}.plist"))
        }
    }

    /// The `LaunchAgents` root under a home directory, or the reason
    /// there is none (mac-login): `$HOME` must be an absolute,
    /// parent-free path to an existing directory below the filesystem
    /// root. Anything else is refused rather than turned into a
    /// directory tree — a home that does not exist is a wrong
    /// environment, not a directory to create, and `/` would seat the
    /// entry where every account's launchd looks.
    pub(super) fn launch_agents_root(home: Option<OsString>) -> Result<PathBuf, String> {
        let home = PathBuf::from(
            home.ok_or_else(|| "no $HOME; the LaunchAgents root is unknown".to_string())?,
        );
        let sane = home.is_absolute()
            && home.parent().is_some()
            && !home
                .components()
                .any(|part| matches!(part, Component::ParentDir))
            && home.is_dir();
        if !sane {
            return Err(format!(
                "$HOME ({}) is not an absolute, parent-free path to an existing directory \
                 below the filesystem root; the LaunchAgents root is unknown",
                printable(&home.display().to_string())
            ));
        }
        Ok(home.join("Library").join("LaunchAgents"))
    }

    fn malformed(what: &str) -> io::Error {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the login entry's plist: {what}"),
        )
    }

    fn unusable_path(why: &str) -> io::Error {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("the executable's path {why}"),
        )
    }

    /// XML character data for a path: `&`, `<`, `>`, and `"` escaped.
    /// Refused, because it cannot be written faithfully: any control
    /// character — a reader turns a carriage return into a newline,
    /// which is another path — and the two noncharacters XML 1.0
    /// forbids, which would make a plist nothing loads.
    fn escape_xml_text(raw: &str) -> io::Result<String> {
        let mut out = String::with_capacity(raw.len());
        for ch in raw.chars() {
            match ch {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                '\u{FFFE}' | '\u{FFFF}' => {
                    return Err(unusable_path("carries a character XML forbids"));
                }
                _ if ch.is_control() => return Err(unusable_path("carries a control character")),
                _ => out.push(ch),
            }
        }
        Ok(out)
    }

    /// The inverse of [`escape_xml_text`]: the five predefined
    /// entities decoded, anything else after an `&` refused.
    pub(super) fn unescape_xml_text(escaped: &str) -> io::Result<String> {
        let mut out = String::with_capacity(escaped.len());
        let mut rest = escaped;
        while let Some(at) = rest.find('&') {
            out.push_str(&rest[..at]);
            let end = rest[at..]
                .find(';')
                .ok_or_else(|| malformed("an unterminated entity"))?
                + at;
            out.push_str(match &rest[at + 1..end] {
                "amp" => "&",
                "lt" => "<",
                "gt" => ">",
                "quot" => "\"",
                "apos" => "'",
                _ => return Err(malformed("an entity this app does not write")),
            });
            rest = &rest[end + 1..];
        }
        out.push_str(rest);
        Ok(out)
    }

    /// The plist's whole content, byte-pinned: the label is the app
    /// id, the arguments carry the exe — an array element, so spaces
    /// need no quoting and launchd never word-splits — XML-escaped,
    /// beside the hidden switch, and `RunAtLoad` fires the entry at
    /// sign-in. The path must be absolute, UTF-8, and writable
    /// faithfully: a login job has no working directory, and `Display`
    /// would mangle what it cannot show into a path that launches
    /// nothing.
    pub(super) fn plist_text(exe: &Path) -> io::Result<String> {
        if !exe.is_absolute() {
            return Err(unusable_path(
                "is not absolute, and a login job has no working directory",
            ));
        }
        let raw = exe
            .to_str()
            .ok_or_else(|| unusable_path("is not valid UTF-8"))?;
        let exe = escape_xml_text(raw)?;
        Ok(format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
             \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n\
             <dict>\n\
             \t<key>Label</key>\n\
             \t<string>{APP_ID}</string>\n\
             \t<key>ProgramArguments</key>\n\
             \t<array>\n\
             \t\t<string>{exe}</string>\n\
             \t\t<string>--hidden</string>\n\
             \t</array>\n\
             \t<key>RunAtLoad</key>\n\
             \t<true/>\n\
             </dict>\n\
             </plist>\n"
        ))
    }

    /// What follows `<key>KEY</key>`, or `None` when there is no such key.
    fn after_key<'a>(plist: &'a str, key: &str) -> Option<&'a str> {
        Some(plist.split_once(&format!("<key>{key}</key>"))?.1)
    }

    /// The `<string>` that opens `body` — the element that follows a
    /// key — or `None` when none does.
    fn leading_string(body: &str) -> Option<&str> {
        let body = body.trim_start().strip_prefix("<string>")?;
        let close = body.find("</string>")?;
        Some(&body[..close])
    }

    /// The body of the `<array>` that opens `body` — empty for
    /// `<array/>` — or `None` when none does or it never closes.
    fn leading_array(body: &str) -> Option<&str> {
        let body = body.trim_start();
        if body.starts_with("<array/>") {
            return Some("");
        }
        let body = body.strip_prefix("<array>")?;
        let close = body.find("</array>")?;
        Some(&body[..close])
    }

    /// The `<string>` elements of an array body, in order; `None` when
    /// the body holds anything else.
    fn array_strings(body: &str) -> Option<Vec<&str>> {
        let mut rest = body.trim();
        let mut strings = Vec::new();
        while !rest.is_empty() {
            rest = rest.strip_prefix("<string>")?;
            let close = rest.find("</string>")?;
            strings.push(&rest[..close]);
            rest = rest[close + "</string>".len()..].trim_start();
        }
        Some(strings)
    }

    /// Best-effort: flush the directory so a rename or a removal just
    /// made survives a crash — the config store's own rule.
    fn flush_dir(dir: &Path) {
        let _ = std::fs::File::open(dir).and_then(|dir| dir.sync_all());
    }

    impl LoginEntry for MacLaunchAgents {
        /// Ours only while the `Label` key carries the app id: a
        /// foreign file at the path answers `None`. A plist that names
        /// us is reported as the entry this app writes or not at all:
        /// the label, then exactly the executable and `--hidden`.
        fn read(&self) -> io::Result<Option<String>> {
            let file = match std::fs::File::open(self.plist_path()) {
                Ok(file) => file,
                Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
                Err(err) => return Err(err),
            };
            let mut plist = String::new();
            file.take(READ_CAP).read_to_string(&mut plist)?;
            let Some(label) = after_key(&plist, "Label").and_then(leading_string) else {
                return Ok(None);
            };
            if unescape_xml_text(label)? != APP_ID {
                return Ok(None);
            }
            let arguments = after_key(&plist, "ProgramArguments")
                .and_then(leading_array)
                .ok_or_else(|| malformed("no ProgramArguments array"))?;
            let strings = array_strings(arguments).ok_or_else(|| malformed("a malformed array"))?;
            let [exe, switch] = strings.as_slice() else {
                return Err(malformed("not the executable and one switch"));
            };
            if exe.is_empty() || *switch != "--hidden" {
                return Err(malformed("not the entry this app writes"));
            }
            Ok(Some(command_line(Path::new(&unescape_xml_text(exe)?))))
        }

        /// The entry lands whole or not at all: a hidden sibling
        /// (`launchd` loads `*.plist` alone) is created for the owner
        /// alone, written and flushed, and renamed over the path — a
        /// rename replaces a symlink rather than writing through it.
        /// Nothing is removed that this process did not create. A
        /// directory this creates is the owner's alone too; one that
        /// stands is left as it is.
        fn set(&self, exe: &Path) -> io::Result<()> {
            let plist = plist_text(exe)?;
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&self.root)?;
            let target = self.plist_path();
            let staged = self.root.join(format!(
                ".{APP_ID}.plist.new.{}-{}",
                std::process::id(),
                STAGED.fetch_add(1, Ordering::Relaxed)
            ));
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&staged)?;
            let written = file
                .write_all(plist.as_bytes())
                .and_then(|()| file.sync_all());
            drop(file);
            if let Err(err) = written {
                let _ = std::fs::remove_file(&staged);
                return Err(err);
            }
            if let Err(err) = std::fs::rename(&staged, &target) {
                let _ = std::fs::remove_file(&staged);
                return Err(err);
            }
            flush_dir(&self.root);
            Ok(())
        }

        fn remove(&self) -> io::Result<()> {
            match std::fs::remove_file(self.plist_path()) {
                Ok(()) => {
                    flush_dir(&self.root);
                    Ok(())
                }
                // A remove of an absent file succeeds: the entry's
                // off twice loses nothing.
                Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(err) => Err(err),
            }
        }
    }
}

/// The entry the setting drives (the spec's Code style): on or off,
/// over this binary's own path. Where the entry cannot exist, nothing
/// here compiles. Windows: the Run key; macOS: the `LaunchAgents`
/// plist.
#[cfg(target_os = "windows")]
pub(crate) fn set_start_at_login(on: bool, exe: &Path) -> Result<(), String> {
    let entry = windows::WindowsRunKey::open()?;
    apply_and_log(&entry, on, exe)
}

#[cfg(target_os = "macos")]
pub(crate) fn set_start_at_login(on: bool, exe: &Path) -> Result<(), String> {
    let entry = macos::MacLaunchAgents::open()?;
    apply_and_log(&entry, on, exe)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};

    /// The fake: the only store these tests touch, on every OS — the
    /// binary it was handed, or its absence, in a cell. It records
    /// what `apply` owns (the path); each real backend's stored shape
    /// is pinned over the real backend.
    struct FakeLoginEntry(RefCell<Option<PathBuf>>);

    impl LoginEntry for FakeLoginEntry {
        fn read(&self) -> std::io::Result<Option<String>> {
            Ok(self.0.borrow().as_deref().map(command_line))
        }

        fn set(&self, exe: &Path) -> std::io::Result<()> {
            *self.0.borrow_mut() = Some(exe.to_path_buf());
            Ok(())
        }

        fn remove(&self) -> std::io::Result<()> {
            *self.0.borrow_mut() = None;
            Ok(())
        }
    }

    /// A store that refuses both ways, for `apply`'s error wording.
    struct RefusingEntry;

    impl LoginEntry for RefusingEntry {
        fn read(&self) -> std::io::Result<Option<String>> {
            Ok(None)
        }

        fn set(&self, _: &Path) -> std::io::Result<()> {
            Err(std::io::Error::other("disk full"))
        }

        fn remove(&self) -> std::io::Result<()> {
            Err(std::io::Error::other("read-only"))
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
        // The setting's whole effect over the fake: on hands the store
        // this binary's path, off removes the entry, and read follows
        // both.
        let key = FakeLoginEntry(RefCell::new(None));
        let exe = Path::new(r"C:\Tools\dropterm.exe");
        apply(true, exe, &key).expect("the entry writes");
        assert_eq!(key.0.borrow().as_deref(), Some(exe));
        assert_eq!(
            key.read().expect("the fake reads"),
            Some(r#""C:\Tools\dropterm.exe" --hidden"#.to_string()),
        );
        apply(false, exe, &key).expect("the entry removes");
        assert_eq!(key.read().expect("the fake reads"), None);
    }

    #[test]
    fn removing_an_absent_entry_succeeds() {
        // Off twice loses nothing: the remove of an absent value
        // answers Ok, the same as the real registry must.
        let key = FakeLoginEntry(RefCell::new(None));
        apply(false, Path::new(r"C:\Tools\dropterm.exe"), &key)
            .expect("a remove of an absent value succeeds");
        assert_eq!(key.read().expect("the fake reads"), None);
    }

    /// A store that writes and cannot be read back: the read feeds a
    /// log line alone.
    struct WrittenButUnreadable;

    impl LoginEntry for WrittenButUnreadable {
        fn read(&self) -> std::io::Result<Option<String>> {
            Err(std::io::Error::other("gone before the read"))
        }

        fn set(&self, _: &Path) -> std::io::Result<()> {
            Ok(())
        }

        fn remove(&self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// The logged line never decides the outcome: an entry that wrote
    /// and cannot be read back still counts as written (the seed moves
    /// on it), and one that failed still counts as failed (the next
    /// echo retries) whatever the read says.
    #[test]
    fn apply_and_log_answers_the_write_whatever_the_read_says() {
        let written = apply_and_log(&WrittenButUnreadable, true, Path::new("/opt/dropterm"));
        assert_eq!(written, Ok(()));
        let refused = apply_and_log(&RefusingEntry, true, Path::new("/opt/dropterm"));
        assert_eq!(
            refused,
            Err("the login entry would not write: disk full".to_string())
        );
    }

    #[test]
    fn a_refused_write_or_remove_is_named() {
        // The echo logs the outcome verbatim, so the line names which
        // half failed and why.
        let write = apply(true, Path::new("/opt/dropterm"), &RefusingEntry).unwrap_err();
        let remove = apply(false, Path::new("/opt/dropterm"), &RefusingEntry).unwrap_err();
        assert_eq!(write, "the login entry would not write: disk full");
        assert_eq!(remove, "the login entry would not remove: read-only");
    }

    /// A per-test scratch directory under the system temp dir, removed
    /// (best-effort) on drop — the config store's own pattern, std
    /// only.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let unique = format!(
                "dropterm-start-at-login-{tag}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let dir = std::env::temp_dir().join(unique);
            std::fs::create_dir_all(&dir).expect("the scratch dir creates");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The macOS backend's pins: over the real `MacLaunchAgents` and a
    /// scratch root, on every Unix host. The scratch directory is
    /// named once per test and per process.
    #[cfg(unix)]
    mod macos_backend {
        use super::*;

        fn plist_path(root: &Path) -> PathBuf {
            root.join(format!("{}.plist", dropterm::core::APP_ID))
        }

        fn write_plist(root: &Path, body: &str) {
            std::fs::write(plist_path(root), body).expect("the fixture writes");
        }

        #[test]
        fn the_plist_template_carries_label_arguments_and_run_at_load() {
            // The template's whole contract: the label is the app id,
            // the arguments carry the exe verbatim beside the hidden
            // switch, and RunAtLoad fires the entry at sign-in.
            let exe = Path::new("/Users/u/Application Support/bin/dropterm");
            let expected = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                 <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
                 \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
                 <plist version=\"1.0\">\n\
                 <dict>\n\
                 \t<key>Label</key>\n\
                 \t<string>{}</string>\n\
                 \t<key>ProgramArguments</key>\n\
                 \t<array>\n\
                 \t\t<string>{}</string>\n\
                 \t\t<string>--hidden</string>\n\
                 \t</array>\n\
                 \t<key>RunAtLoad</key>\n\
                 \t<true/>\n\
                 </dict>\n\
                 </plist>\n",
                dropterm::core::APP_ID,
                exe.display(),
            );
            assert_eq!(
                macos::plist_text(exe).expect("an ordinary path writes"),
                expected
            );
        }

        /// A path with XML-significant characters — legal on APFS —
        /// is escaped into a plist `launchd` accepts and read decodes
        /// back. Unescaped, `&` alone makes a plist that loads nothing
        /// and a directory named `>` can close the string and add
        /// keys.
        #[test]
        fn the_plist_escapes_xml_significant_characters_and_read_decodes_them() {
            let temp = TempDir::new("escaped");
            let entry = macos::MacLaunchAgents::with_root(temp.path().to_path_buf());
            let exe = Path::new("/Users/R&D <tools> \"quoted\"/dropterm");

            entry.set(exe).expect("the entry writes");
            let plist = std::fs::read_to_string(plist_path(temp.path())).expect("the plist reads");
            assert!(
                plist.contains(
                    "<string>/Users/R&amp;D &lt;tools&gt; &quot;quoted&quot;/dropterm</string>"
                ),
                "the path is escaped: {plist}"
            );
            assert_eq!(
                entry.read().expect("the entry reads"),
                Some(command_line(exe)),
                "read decodes the path back"
            );
        }

        #[test]
        fn a_non_utf8_executable_path_refuses_the_entry() {
            // `Display` would mangle such a path into one that
            // launches nothing; it is refused instead.
            use std::os::unix::ffi::OsStrExt as _;

            let exe = Path::new(std::ffi::OsStr::from_bytes(b"/Users/u/\xff/dropterm"));
            assert_eq!(
                macos::plist_text(exe)
                    .expect_err("a non-UTF-8 path is refused")
                    .kind(),
                std::io::ErrorKind::InvalidInput
            );
        }

        /// The root's whole rule, each guard over an input that
        /// satisfies the other two — so no guard hides behind another
        /// (`is_dir()` alone refuses every path that does not exist).
        #[test]
        fn the_launch_agents_root_takes_an_absolute_traversing_free_directory_alone() {
            let temp = TempDir::new("root");
            let sub = temp.path().join("sub");
            std::fs::create_dir(&sub).expect("the fixture directory creates");
            let file = temp.path().join("a-file");
            std::fs::write(&file, "not a home").expect("the fixture file writes");

            assert_eq!(
                macos::launch_agents_root(Some(temp.path().as_os_str().to_owned())),
                Ok(temp.path().join("Library").join("LaunchAgents")),
                "an ordinary home is accepted"
            );
            for home in [
                None,
                Some("".into()),
                Some(".".into()),
                Some(sub.join("..").into_os_string()),
                Some(file.into_os_string()),
                Some(temp.path().join("no-such-home").into_os_string()),
                Some(std::path::Path::new("/").as_os_str().to_owned()),
            ] {
                assert!(
                    macos::launch_agents_root(home.clone()).is_err(),
                    "a home that is unset, empty, relative, parent-traversing, a file, \
                     absent, or the filesystem root is refused: {home:?}"
                );
            }
        }

        #[test]
        fn read_answers_none_for_a_foreign_plist() {
            let temp = TempDir::new("foreign");
            let entry = macos::MacLaunchAgents::with_root(temp.path().to_path_buf());
            write_plist(
                temp.path(),
                "<dict>\n\t<key>Label</key>\n\t<string>com.example.other</string>\n\t<key>ProgramArguments</key>\n\t<array>\n\t\t<string>/bin/ls</string>\n\t</array>\n</dict>\n",
            );
            assert_eq!(entry.read().expect("the foreign file reads"), None);
        }

        #[test]
        fn read_refuses_our_label_with_no_arguments_array() {
            let temp = TempDir::new("no-array");
            let entry = macos::MacLaunchAgents::with_root(temp.path().to_path_buf());
            write_plist(
                temp.path(),
                &format!(
                    "<dict>\n\t<key>Label</key>\n\t<string>{APP}</string>\n</dict>\n",
                    APP = dropterm::core::APP_ID
                ),
            );
            assert_eq!(
                entry.read().expect_err("our label with no array").kind(),
                std::io::ErrorKind::InvalidData
            );
        }

        #[test]
        fn read_refuses_an_empty_arguments_array_even_with_a_later_string() {
            // An empty array followed by another key's string must not
            // be misread as the executable.
            let temp = TempDir::new("empty-array");
            let entry = macos::MacLaunchAgents::with_root(temp.path().to_path_buf());
            write_plist(
                temp.path(),
                &format!(
                    "<dict>\n\t<key>Label</key>\n\t<string>{APP}</string>\n\t<key>ProgramArguments</key>\n\t<array/>\n\t<key>StandardOutPath</key>\n\t<string>/tmp/out.log</string>\n</dict>\n",
                    APP = dropterm::core::APP_ID
                ),
            );
            assert_eq!(
                entry.read().expect_err("an empty array").kind(),
                std::io::ErrorKind::InvalidData
            );
        }

        #[test]
        fn read_refuses_an_unterminated_argument() {
            let temp = TempDir::new("unterminated");
            let entry = macos::MacLaunchAgents::with_root(temp.path().to_path_buf());
            write_plist(
                temp.path(),
                &format!(
                    "<dict>\n\t<key>Label</key>\n\t<string>{APP}</string>\n\t<key>ProgramArguments</key>\n\t<array>\n\t\t<string>/Users/u/dropterm\n\t</array>\n</dict>\n",
                    APP = dropterm::core::APP_ID
                ),
            );
            assert_eq!(
                entry.read().expect_err("an unterminated argument").kind(),
                std::io::ErrorKind::InvalidData
            );
        }

        #[test]
        fn set_creates_a_missing_launch_agents_directory() {
            // A fresh account has no `~/Library/LaunchAgents`: the
            // first switch-on creates it.
            let temp = TempDir::new("missing-root");
            let root = temp.path().join("Library").join("LaunchAgents");
            assert!(!root.exists(), "the fixture starts without the directory");
            macos::MacLaunchAgents::with_root(root.clone())
                .set(Path::new("/Users/u/bin/dropterm"))
                .expect("the entry writes");
            assert!(
                plist_path(&root).is_file(),
                "the plist lands under the created directory"
            );
        }

        #[test]
        fn set_writes_the_plist_for_its_owner_alone() {
            // Whatever the launching shell's umask, the entry carries
            // no bit for group or other: a login item is the owner's.
            use std::os::unix::fs::PermissionsExt as _;

            let temp = TempDir::new("owner-only");
            let entry = macos::MacLaunchAgents::with_root(temp.path().to_path_buf());
            entry
                .set(Path::new("/Users/u/bin/dropterm"))
                .expect("the entry writes");
            let mode = std::fs::metadata(plist_path(temp.path()))
                .expect("the plist reads")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }

        #[test]
        fn a_failed_write_or_remove_names_its_half() {
            // An unwritable root fails the write; a directory sitting
            // where the plist belongs fails the remove — and `apply`
            // names which.
            let temp = TempDir::new("failures");
            let blocker = temp.path().join("not-a-directory");
            std::fs::write(&blocker, "a file").expect("the blocker writes");
            let exe = Path::new("/Users/u/bin/dropterm");
            let write = apply(
                true,
                exe,
                &macos::MacLaunchAgents::with_root(blocker.join("Library").join("LaunchAgents")),
            )
            .expect_err("a root under a file cannot be created");
            assert!(
                write.starts_with("the login entry would not write: "),
                "{write}"
            );

            std::fs::create_dir(plist_path(temp.path())).expect("the fixture directory creates");
            let remove = apply(
                false,
                exe,
                &macos::MacLaunchAgents::with_root(temp.path().to_path_buf()),
            )
            .expect_err("a directory is not the entry");
            assert!(
                remove.starts_with("the login entry would not remove: "),
                "{remove}"
            );
        }

        fn plist_name() -> std::ffi::OsString {
            std::ffi::OsString::from(format!("{}.plist", dropterm::core::APP_ID))
        }

        /// What stands in the root, by name, sorted — the plist alone
        /// when nothing is left staged.
        fn entries_in(root: &Path) -> Vec<std::ffi::OsString> {
            let mut names: Vec<_> = std::fs::read_dir(root)
                .expect("the root lists")
                .map(|entry| entry.expect("an entry").file_name())
                .collect();
            names.sort();
            names
        }

        const EXE: &str = "/Users/u/bin/dropterm";

        #[test]
        fn remove_takes_the_entry_and_tolerates_a_second_remove() {
            let temp = TempDir::new("remove");
            let entry = macos::MacLaunchAgents::with_root(temp.path().to_path_buf());
            entry.set(Path::new(EXE)).expect("the entry writes");

            entry.remove().expect("the entry removes");
            assert!(!plist_path(temp.path()).exists(), "the plist is gone");
            assert_eq!(entry.read().expect("the entry reads"), None);
            entry.remove().expect("a remove of an absent file succeeds");
        }

        /// A rewrite lands the same bytes over the standing file, with
        /// no staged sibling left behind.
        #[test]
        fn a_rewrite_lands_the_same_bytes_and_leaves_nothing_staged() {
            let temp = TempDir::new("rewrite");
            let entry = macos::MacLaunchAgents::with_root(temp.path().to_path_buf());
            entry.set(Path::new(EXE)).expect("the entry writes");
            let first = std::fs::read(plist_path(temp.path())).expect("the plist reads");

            entry.set(Path::new(EXE)).expect("the entry writes again");

            assert_eq!(
                std::fs::read(plist_path(temp.path())).expect("the plist reads"),
                first,
                "a rewrite lands the same bytes"
            );
            assert_eq!(entries_in(temp.path()), [plist_name()]);
        }

        /// A plist already standing — an earlier write's, or one made
        /// with a looser mode — is replaced whole: the new executable,
        /// the owner-only mode, nothing staged.
        #[test]
        fn set_replaces_a_standing_plist_with_one_for_the_owner_alone() {
            use std::os::unix::fs::PermissionsExt as _;

            let temp = TempDir::new("in-place");
            let entry = macos::MacLaunchAgents::with_root(temp.path().to_path_buf());
            entry
                .set(Path::new("/Users/u/elsewhere/dropterm"))
                .expect("the first entry writes");
            std::fs::set_permissions(
                plist_path(temp.path()),
                std::fs::Permissions::from_mode(0o644),
            )
            .expect("the fixture loosens the mode");

            entry
                .set(Path::new(EXE))
                .expect("the entry writes over the standing one");

            assert_eq!(
                entry.read().expect("the entry reads"),
                Some(command_line(Path::new(EXE)))
            );
            assert_eq!(
                std::fs::metadata(plist_path(temp.path()))
                    .expect("the plist reads")
                    .permissions()
                    .mode()
                    & 0o777,
                0o600,
                "the replacement is the owner's alone"
            );
            assert_eq!(entries_in(temp.path()), [plist_name()]);
        }

        /// A link standing where the plist belongs — a dotfiles
        /// manager's, or one planted where someone else can write — is
        /// replaced by a real file, and whatever it pointed at is not
        /// touched: the rename replaces the link instead of following it.
        #[test]
        fn set_replaces_a_symlink_instead_of_writing_through_it() {
            use std::os::unix::fs::PermissionsExt as _;

            let temp = TempDir::new("symlink");
            let entry = macos::MacLaunchAgents::with_root(temp.path().to_path_buf());
            let canary = temp.path().join("canary");
            std::fs::write(&canary, "untouched").expect("the canary writes");
            std::os::unix::fs::symlink(&canary, plist_path(temp.path()))
                .expect("the fixture links");

            entry.set(Path::new(EXE)).expect("the entry writes");

            assert_eq!(
                std::fs::read_to_string(&canary).expect("the canary reads"),
                "untouched",
                "nothing is written through the link"
            );
            let standing =
                std::fs::symlink_metadata(plist_path(temp.path())).expect("the plist reads");
            assert!(
                !standing.file_type().is_symlink(),
                "the link gives way to a real file"
            );
            assert_eq!(standing.permissions().mode() & 0o777, 0o600);
            assert_eq!(
                entry.read().expect("the entry reads"),
                Some(command_line(Path::new(EXE)))
            );
        }

        /// A directory sitting where the plist belongs stops the
        /// rename: the write fails, and the staged sibling goes with
        /// the failure.
        #[test]
        fn set_leaves_nothing_staged_when_the_rename_fails() {
            let temp = TempDir::new("rename-fails");
            let entry = macos::MacLaunchAgents::with_root(temp.path().to_path_buf());
            std::fs::create_dir(plist_path(temp.path())).expect("the fixture directory creates");

            entry
                .set(Path::new(EXE))
                .expect_err("a directory is not replaced by the plist");

            assert_eq!(
                entries_in(temp.path()),
                [plist_name()],
                "only the blocking directory is left"
            );
        }

        /// The root itself a regular file: there is no directory to
        /// stage in, so the write fails and writes nothing.
        #[test]
        fn set_refuses_a_root_that_is_a_file() {
            let temp = TempDir::new("root-is-file");
            let blocker = temp.path().join("LaunchAgents");
            std::fs::write(&blocker, "a file").expect("the blocker writes");

            macos::MacLaunchAgents::with_root(blocker)
                .set(Path::new(EXE))
                .expect_err("a file is not a directory to write in");

            assert_eq!(
                entries_in(temp.path()),
                [std::ffi::OsString::from("LaunchAgents")],
                "the blocker alone is left"
            );
        }

        /// A directory the entry creates is the owner's alone.
        #[test]
        fn a_directory_the_entry_creates_is_the_owner_s_alone() {
            use std::os::unix::fs::PermissionsExt as _;

            let temp = TempDir::new("dir-mode");
            let created = temp.path().join("Library").join("LaunchAgents");
            macos::MacLaunchAgents::with_root(created.clone())
                .set(Path::new(EXE))
                .expect("the entry writes");

            assert_eq!(
                std::fs::metadata(&created)
                    .expect("the directory reads")
                    .permissions()
                    .mode()
                    & 0o777,
                0o700
            );
        }

        /// A directory that already stands keeps its mode: the usual
        /// `755` of an account's own folders is not the entry's to change.
        #[test]
        fn a_standing_directory_keeps_its_mode() {
            use std::os::unix::fs::PermissionsExt as _;

            let temp = TempDir::new("standing-dir");
            let standing = temp.path().join("LaunchAgents");
            std::fs::create_dir(&standing).expect("the fixture directory creates");
            std::fs::set_permissions(&standing, std::fs::Permissions::from_mode(0o755))
                .expect("the fixture sets the mode");

            macos::MacLaunchAgents::with_root(standing.clone())
                .set(Path::new(EXE))
                .expect("the entry writes into the standing directory");

            assert_eq!(
                std::fs::metadata(&standing)
                    .expect("the directory reads")
                    .permissions()
                    .mode()
                    & 0o777,
                0o755
            );
        }

        /// A relative executable names no login executable: a launchd
        /// job has no working directory to resolve it against.
        #[test]
        fn a_relative_executable_path_refuses_the_entry() {
            let temp = TempDir::new("relative-exe");
            let entry = macos::MacLaunchAgents::with_root(temp.path().to_path_buf());

            let refused = entry
                .set(Path::new("bin/dropterm"))
                .expect_err("a relative path is refused");

            assert_eq!(refused.kind(), std::io::ErrorKind::InvalidInput);
            assert!(entries_in(temp.path()).is_empty(), "nothing is written");
        }

        /// A path with a control character cannot be written into XML
        /// faithfully — a reader normalizes a carriage return into a
        /// newline, which is another path — and the two noncharacters
        /// make a document no parser loads. Each is refused, and
        /// nothing lands on disk.
        #[test]
        fn the_plist_refuses_control_and_xml_forbidden_characters() {
            let temp = TempDir::new("forbidden");
            let entry = macos::MacLaunchAgents::with_root(temp.path().to_path_buf());
            for forbidden in [
                "\r", "\n", "\t", "\x07", "\u{85}", "\u{9b}", "\u{fffe}", "\u{ffff}",
            ] {
                let exe = PathBuf::from(format!("/Users/u/dir{forbidden}/dropterm"));
                let refused = entry
                    .set(&exe)
                    .expect_err(&format!("a path with {forbidden:?} is refused"));
                assert_eq!(
                    refused.kind(),
                    std::io::ErrorKind::InvalidInput,
                    "{forbidden:?}"
                );
                assert!(
                    entries_in(temp.path()).is_empty(),
                    "nothing is written for {forbidden:?}"
                );
            }
        }

        #[test]
        fn read_refuses_a_binary_plist() {
            // `plutil -convert binary1` and `defaults` write this form;
            // it is not ours to read.
            let temp = TempDir::new("binary");
            let entry = macos::MacLaunchAgents::with_root(temp.path().to_path_buf());
            std::fs::write(
                plist_path(temp.path()),
                b"bplist00\xd0\xcf\x11\xe0\xa1\xb1\xc1\xd1",
            )
            .expect("the fixture writes");
            assert_eq!(
                entry.read().expect_err("a binary plist is not read").kind(),
                std::io::ErrorKind::InvalidData
            );
        }

        #[test]
        fn read_answers_none_for_a_plist_with_no_label() {
            // No `Label` key: not a launchd job of ours, whatever else
            // it carries.
            let temp = TempDir::new("no-label");
            let entry = macos::MacLaunchAgents::with_root(temp.path().to_path_buf());
            write_plist(
                temp.path(),
                "<dict>\n\t<key>ProgramArguments</key>\n\t<array>\n\t\t<string>/bin/ls</string>\n\t</array>\n</dict>\n",
            );
            assert_eq!(entry.read().expect("the file reads"), None);
        }

        #[test]
        fn read_refuses_an_unclosed_arguments_array() {
            let temp = TempDir::new("unclosed-array");
            let entry = macos::MacLaunchAgents::with_root(temp.path().to_path_buf());
            write_plist(
                temp.path(),
                &format!(
                    "<dict>\n\t<key>Label</key>\n\t<string>{APP}</string>\n\t<key>ProgramArguments</key>\n\t<array>\n\t\t<string>{EXE}</string>\n\t\t<string>--hidden</string>\n</dict>\n",
                    APP = dropterm::core::APP_ID
                ),
            );
            assert_eq!(
                entry.read().expect_err("an unclosed array").kind(),
                std::io::ErrorKind::InvalidData
            );
        }

        #[test]
        fn read_refuses_an_empty_element_array() {
            let temp = TempDir::new("empty-element-array");
            let entry = macos::MacLaunchAgents::with_root(temp.path().to_path_buf());
            write_plist(
                temp.path(),
                &format!(
                    "<dict>\n\t<key>Label</key>\n\t<string>{APP}</string>\n\t<key>ProgramArguments</key>\n\t<array></array>\n</dict>\n",
                    APP = dropterm::core::APP_ID
                ),
            );
            assert_eq!(
                entry.read().expect_err("an empty element array").kind(),
                std::io::ErrorKind::InvalidData
            );
        }

        /// `read()` reports the entry this app writes, never a guess:
        /// a plist under our label whose arguments are not exactly the
        /// executable and `--hidden` is an error, not a line that says
        /// otherwise.
        #[test]
        fn read_refuses_arguments_this_app_did_not_write() {
            let temp = TempDir::new("not-ours");
            let entry = macos::MacLaunchAgents::with_root(temp.path().to_path_buf());
            let label = format!(
                "<key>Label</key>\n\t<string>{}</string>\n",
                dropterm::core::APP_ID
            );
            for arguments in [
                "<array>\n\t\t<string>/Users/u/bin/dropterm</string>\n\t</array>",
                "<array>\n\t\t<string>/Users/u/bin/dropterm</string>\n\t\t<string>--visible</string>\n\t</array>",
                "<array>\n\t\t<string>/Users/u/bin/dropterm</string>\n\t\t<string>--hidden</string>\n\t\t<string>--extra</string>\n\t</array>",
                "<array>\n\t\t<string></string>\n\t\t<string>--hidden</string>\n\t</array>",
                "<array>\n\t\t<integer>0</integer>\n\t\t<string>/Users/u/bin/dropterm</string>\n\t\t<string>--hidden</string>\n\t</array>",
                "<array>\n\t\t<string>/bin/sh</string>\n\t\t<string>-c</string>\n\t\t<string>id</string>\n\t</array>",
            ] {
                write_plist(
                    temp.path(),
                    &format!(
                        "<dict>\n\t{label}\t<key>ProgramArguments</key>\n\t{arguments}\n</dict>\n"
                    ),
                );
                let refused = entry
                    .read()
                    .expect_err(&format!("not the entry this app writes: {arguments}"));
                assert_eq!(
                    refused.kind(),
                    std::io::ErrorKind::InvalidData,
                    "{arguments}"
                );
            }
        }

        #[test]
        fn the_entity_decoder_decodes_the_five_and_refuses_the_rest() {
            // The five predefined entities, in one run and apart.
            assert_eq!(
                macos::unescape_xml_text("&amp;&lt;&gt;&quot;&apos;").expect("the five decode"),
                "&<>\"'"
            );
            assert_eq!(
                macos::unescape_xml_text("/Users/R&amp;D/bin").expect("a path decodes"),
                "/Users/R&D/bin"
            );
            // Our template never writes another entity; a numeric one or
            // a name we do not know is refused, not passed through.
            for foreign in ["&amp", "&bogus;", "&#38;"] {
                assert_eq!(
                    macos::unescape_xml_text(foreign)
                        .expect_err("an entity we do not write")
                        .kind(),
                    std::io::ErrorKind::InvalidData,
                    "{foreign}"
                );
            }
        }
    }
}

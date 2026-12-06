/// Pins `XDG_STATE_HOME` to `dir` for the guard's lifetime and
/// restores the process's prior value on drop — the quit tests'
/// session writes land inside `dir`, never the developer's own
/// state (the TERM test's save/restore precedent; no parallel test
/// of this crate reads the real state dir).
pub(super) struct XdgStateRedirect(Option<std::ffi::OsString>);

impl XdgStateRedirect {
    pub(super) fn to(dir: &std::path::Path) -> Self {
        // SAFETY: single-threaded within the owning test's
        // critical section; restored in Drop below.
        unsafe {
            let prior = std::env::var_os("XDG_STATE_HOME");
            std::env::set_var("XDG_STATE_HOME", dir);
            Self(prior)
        }
    }
}

impl Drop for XdgStateRedirect {
    fn drop(&mut self) {
        // SAFETY: as above — restoring what the process carried.
        unsafe {
            match self.0.take() {
                Some(value) => std::env::set_var("XDG_STATE_HOME", value),
                None => std::env::remove_var("XDG_STATE_HOME"),
            }
        }
    }
}

/// A per-test scratch dir under the system temp dir, removed
/// best-effort on drop (the lua-host suite's own shape).
pub(super) struct ScratchDir(pub(super) std::path::PathBuf);

impl ScratchDir {
    pub(super) fn new(tag: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let unique = format!(
            "dropterm-shell-segments-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        );
        let path = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&path).expect("create scratch dir");
        Self(path)
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// Hand a scratch dir to the keeper: it lives as long as the test.
pub(super) fn keep_scratch(dir: ScratchDir) {
    KEPT_SCRATCH.with(|kept| kept.borrow_mut().push(dir));
}

thread_local! {
    /// The scratch dirs the mount harnesses build their fixtures
    /// in, kept for the test thread's own life. A `ScratchDir`
    /// removes itself on drop, and the interpreter loads a plugin
    /// on its own thread after the mount returns: a dir that was a
    /// harness local was gone before the scan, and the host found
    /// an empty plugins dir and no listener.
    static KEPT_SCRATCH: std::cell::RefCell<Vec<ScratchDir>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

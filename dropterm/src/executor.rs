// SPDX-License-Identifier: GPL-3.0-only

//! The surface executors: one module per window-system backend, each
//! turning [`SurfaceIntent`]s into its own inspectable action list
//! (the [`SurfaceExecutor`] trait's one seam). The layer-shell
//! translation lives in [`layer_shell`] (Linux); the shared `PopUp`
//! translation lives in [`popup`] (every system — mac's backend and
//! Windows' drop-down boot it; on Linux only its tests construct it).
//! The shell above applies whichever action list its executor yields;
//! nothing here is shared but the vocabulary in [`dropterm::core`].

#[cfg(target_os = "linux")]
mod layer_shell;
#[cfg(target_os = "linux")]
pub(crate) use layer_shell::*;

// Every system (windows-surface task 2): mac's shell and, from task
// 3, Windows' shell construct the executor; Linux's build does not —
// the allowance keeps the unconstructed core from failing the
// non-test build's dead_code gate (the theme_gen shape).
#[allow(
    dead_code,
    reason = "the shared PopUp core compiles everywhere; Linux constructs it only in its tests"
)]
pub(crate) mod popup;

// Every system (windows-surface task 8): the Windows rule's home —
// `reconcile` answering every shape with one in-place move-and-size.
// popup picks it by cfg on Windows; on Linux and mac only its pins
// call it, so the allowance rides here like popup's.
#[allow(
    dead_code,
    reason = "the Windows rule compiles everywhere; its reconcile is called by the executor on Windows and by its pins everywhere"
)]
pub(crate) mod windows;

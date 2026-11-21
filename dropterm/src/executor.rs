// SPDX-License-Identifier: GPL-3.0-only

//! The surface executors: one module per window-system backend, each
//! turning [`SurfaceIntent`]s into its own inspectable action list
//! (the [`SurfaceExecutor`] trait's one seam). The layer-shell
//! translation lives in [`layer_shell`] (Linux); the PopUp-panel
//! translation lives in [`macos`] — each compiled exactly where its
//! backend exists, so neither graph ever carries the other's code.
//! The shell above applies whichever action list its executor yields;
//! nothing here is shared but the vocabulary in [`dropterm::core`].

#[cfg(target_os = "linux")]
mod layer_shell;
#[cfg(target_os = "linux")]
pub(crate) use layer_shell::*;

#[cfg(target_os = "macos")]
pub(crate) mod macos;

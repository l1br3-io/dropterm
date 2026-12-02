// SPDX-License-Identifier: GPL-3.0-only

//! The stub's pins (plugin-stub chunk): `plugin-kit/dropterm.lua` is
//! held to the vocabulary and to the documented shapes — byte-compiled
//! with the crate's vendored Lua 5.4 (never executed), its annotated
//! names held equal to `core::plugins_vocabulary`'s runtime rows both
//! directions, and its shape classes held to the field lists the docs
//! and the host's validators use. Paths from `CARGO_MANIFEST_DIR`, the
//! lib through `dropterm::core` — the house shape of the sibling pins.

use std::path::{Path, PathBuf};

/// The stub's path: the kit file beside the schema, from the package
/// manifest dir up to the repo root.
fn stub_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("plugin-kit")
        .join("dropterm.lua")
}

/// The stub's text.
fn stub_source() -> String {
    std::fs::read_to_string(stub_path()).expect("read plugin-kit/dropterm.lua")
}

/// The stub byte-compiles (chunk Task 1): valid Lua 5.4 syntax under
/// the vendored interpreter the host itself runs — a syntax error
/// would break every LSP that reads the file. Compile only:
/// `into_function` loads the chunk without running it (mlua's
/// documented load-only path, the check function's own); the function
/// is dropped uncalled, so the stub never executes.
#[test]
fn stub_pin_the_stub_byte_compiles_with_the_vendored_interpreter() {
    let lua = mlua::Lua::new();
    lua.load(stub_source())
        .set_name("dropterm.lua")
        .into_function()
        .expect("plugin-kit/dropterm.lua byte-compiles as Lua 5.4");
}

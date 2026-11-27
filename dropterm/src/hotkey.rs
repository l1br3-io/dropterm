// SPDX-License-Identifier: GPL-3.0-only

//! The summon hotkey's mac registration shell (macos-hotkey): the
//! portable half lives in [`dropterm::core::hotkey`] — the parser and
//! its truth table — and this module converts a parsed chord onto
//! `global-hotkey`'s Carbon-backed registration and feeds the fired
//! key into the same toggle decision the forwarded CLI verb uses.
//! mh-2 seats the probe: the binding-crate integration's registration
//! evidence, hand-run (it holds a real global key for its duration),
//! while delivery itself is the owner-walked C2 row — hardware truth
//! never CI-faked.

#[cfg(all(test, target_os = "macos"))]
mod probe {
    // mh-2's integration probe (decision 1): the crate's manager
    // comes up in a plain mac process, takes a throwaway key
    // (F19 — nothing a user binds), reports it registered, and lets
    // it go cleanly. Registration is the agent-observable half of
    // the probe; delivery rides the GPUI loop mh-3 wires (the
    // crate's designed integration for NSApp-loop applications —
    // the same shape winit/tao run) and the owner's C2 walk pins
    // the end-to-end truth.
    #[test]
    #[ignore = "hand-run probe: registers a real global hotkey (F19) for its duration; run with just test the_probe_registers_and_releases_a_thrownaway_key -- --exact --ignored"]
    fn the_probe_registers_and_releases_a_thrownaway_key() {
        use global_hotkey::hotkey::{Code, HotKey};

        let manager = global_hotkey::GlobalHotKeyManager::new()
            .expect("the manager comes up on the mac");
        let throwaway = HotKey::new(None, Code::F19);
        // Carbon's RegisterEventHotKey answers noErr — the crate's
        // Ok — the registration evidence itself.
        manager
            .register(throwaway)
            .expect("the throwaway key registers");
        manager
            .unregister(throwaway)
            .expect("the throwaway key releases");
    }
}

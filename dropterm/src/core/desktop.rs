// SPDX-License-Identifier: GPL-3.0-only

//! The session's desktop family: what `XDG_CURRENT_DESKTOP` names,
//! read as a pure value so every target can ask. The summon guidance
//! is written around the family (Linux's `core::global_shortcut`
//! re-exports it), and Settings badges the Advanced section
//! experimental off COSMIC. A mac or a Windows session has no such
//! variable and answers [`Environment::Other`] through the same rule,
//! so no consumer carries a second detection to drift.

/// The desktop family the session runs under.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Environment {
    /// A COSMIC session — the walk is COSMIC's custom-shortcut page,
    /// and the deep link exists.
    Cosmic,
    /// Anything else — the generic DE-shortcut walk.
    #[default]
    Other,
}

/// Read the session family from `XDG_CURRENT_DESKTOP`'s value
/// (colon-separated per the spec; `None` is no session variable).
pub fn detect_environment(desktop: Option<&str>) -> Environment {
    match desktop {
        Some(desktop)
            if desktop
                .split(':')
                .any(|part| part.eq_ignore_ascii_case("cosmic")) =>
        {
            Environment::Cosmic
        }
        _ => Environment::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environment_detection_reads_the_session_variable() {
        assert_eq!(detect_environment(Some("COSMIC")), Environment::Cosmic);
        assert_eq!(detect_environment(Some("cosmic")), Environment::Cosmic);
        assert_eq!(detect_environment(Some("COSMIC:foo")), Environment::Cosmic);
        assert_eq!(detect_environment(Some("GNOME")), Environment::Other);
        assert_eq!(detect_environment(None), Environment::Other);
    }
}

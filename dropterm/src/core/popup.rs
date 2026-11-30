// SPDX-License-Identifier: GPL-3.0-only

//! The popup seat's pure model (settings-popup spec): the one decision
//! a popup makes without a window. Everything else in the seat, the
//! layer over the terminal's column, the keyboard's rules, and the
//! one-popup rule, reads a window or the session and lives shell-side.
//! A later popup (`onboarding-popup`, `about-popup`) builds on these
//! names.

/// How Settings lays out its pages at a popup's width (settings-popup
/// spec, R2, 2026-11-30).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavMode {
    /// The page column beside the content.
    Column,
    /// No column: the header carries a dropdown naming the open page.
    Dropdown,
}

/// The narrowest popup, in px, that keeps the page column
/// (settings-popup spec, R2): the old Settings window's floor, the
/// width at which the 240 px page column leaves the content its 208 px
/// control column. Below it the header carries a dropdown.
pub const NAV_COLUMN_MIN_PX: f32 = 640.0;

/// How Settings lays out its pages at a popup's width (settings-popup
/// spec, R2). Pure by design: the view measures, this only decides, so
/// the threshold is pinned with no window.
pub fn nav_mode(popup_width_px: f32) -> NavMode {
    if popup_width_px < NAV_COLUMN_MIN_PX {
        NavMode::Dropdown
    } else {
        NavMode::Column
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Below the threshold the page column is gone and the header
    /// carries a dropdown (R2).
    #[test]
    fn below_the_threshold_the_pages_are_a_dropdown() {
        assert_eq!(nav_mode(639.9), NavMode::Dropdown);
    }

    /// At the threshold, and at any width above it, the column shows
    /// (R2).
    #[test]
    fn at_the_threshold_the_column_shows() {
        assert_eq!(nav_mode(640.0), NavMode::Column);
        assert_eq!(nav_mode(1280.0), NavMode::Column);
    }

    /// The threshold is the old Settings window's floor (R2): the
    /// width at which the 240 px page column leaves the content its
    /// 208 px control column.
    #[test]
    fn the_threshold_is_the_old_windows_floor() {
        assert_eq!(NAV_COLUMN_MIN_PX, 640.0);
    }
}

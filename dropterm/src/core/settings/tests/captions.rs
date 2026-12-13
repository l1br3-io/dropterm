use super::*;

/// The keys a caption renders for: the section pages' rows plus the
/// Side panel page's two gate switches, which `control_row` draws
/// outside any section.
fn caption_keys() -> Vec<ConfigKey> {
    let mut keys: Vec<ConfigKey> = section_keys();
    keys.push(ConfigKey::PanelRailEnabled);
    keys.push(ConfigKey::LeftRailEnabled);
    keys
}

#[test]
fn every_caption_rendered_key_s_description_is_the_spec_s_table() {
    // The wording table of SPEC-settings-captions.md, byte-exact: a
    // wording change edits the spec and this pin in the same commit.
    let table = [
        (ConfigKey::FontName, "Typeface the terminal renders in"),
        (ConfigKey::FontSize, "Point size of the terminal text"),
        (ConfigKey::Opacity, "How opaque the terminal background is"),
        (
            ConfigKey::ColorSchemeDark,
            "Scheme while the system is in dark mode",
        ),
        (
            ConfigKey::ColorSchemeLight,
            "Scheme while the system is in light mode",
        ),
        (
            ConfigKey::ThemePreference,
            "Follow the OS theme, or pin dark or light",
        ),
        (
            ConfigKey::BackgroundImage,
            "Image painted under the terminal grid",
        ),
        (
            ConfigKey::BackgroundImageMode,
            "How the image fills the pane",
        ),
        (
            ConfigKey::BackgroundImageOpacity,
            "How much of the image shows through",
        ),
        (
            ConfigKey::HeightPercent,
            "Surface height as a share of the screen",
        ),
        (
            ConfigKey::WidthPercent,
            "Surface width as a share of the screen",
        ),
        (
            ConfigKey::HAlign,
            "Horizontal placement when narrower than full width",
        ),
        (ConfigKey::Edge, "The screen edge the terminal drops from"),
        (
            ConfigKey::HideButtonEnabled,
            "The hide arrow at the strip's left end",
        ),
        (
            ConfigKey::NewTabAfterCurrent,
            "New tabs land beside the active tab instead of the list's end",
        ),
        (
            ConfigKey::NewTabCwd,
            "Where plain new tabs open — a default profile still owns plain spawns",
        ),
        (
            ConfigKey::CloseConfirmationEnabled,
            "Ask first while a foreground process runs",
        ),
        (
            ConfigKey::SessionPersistenceEnabled,
            "Save on change, restore on launch — a flip lands at the next save",
        ),
        (
            ConfigKey::HideOnFocusLoss,
            "Hide the terminal when another window takes focus",
        ),
        (
            ConfigKey::SlideAnimationEnabled,
            "Animate show and hide with a 150 ms slide",
        ),
        (
            ConfigKey::Shell,
            "The shell new tabs run — a default profile still owns plain spawns",
        ),
        (
            ConfigKey::Args,
            "Extra arguments for the shell — new tabs only",
        ),
        (
            ConfigKey::DefaultCwd,
            "Where the Default mode opens new tabs — a default profile still owns plain spawns",
        ),
        (
            ConfigKey::ScrollbackLines,
            "Lines of history each tab keeps — new tabs only",
        ),
        (
            ConfigKey::ScrollbarVisible,
            "The scrollbar at the pane's right edge",
        ),
        (
            ConfigKey::BellNotificationEnabled,
            "Notify when a bell rings while hidden",
        ),
        (
            ConfigKey::CommandFinishNotificationEnabled,
            "Notify when a command finishes while hidden",
        ),
        (
            ConfigKey::CommandFinishNotificationAfterSecs,
            "Minimum run time a command needs to notify",
        ),
        (
            ConfigKey::ImagesEnabled,
            "Decode and render inline images in the grid",
        ),
        (
            ConfigKey::ShellIntegration,
            "Prompt marks, exit codes, and cwd for spawned shells — new tabs only",
        ),
        (
            ConfigKey::InputMode,
            "Rich suggestions over the prompt, or the bare shell",
        ),
        (
            ConfigKey::InputGhost,
            "The grey inline suggestion ahead of the cursor",
        ),
        (
            ConfigKey::InputMenu,
            "The suggestion menu above the prompt line",
        ),
        (
            ConfigKey::InputAutoPopup,
            "Pop the menu as you type; off leaves it to Tab",
        ),
        (
            ConfigKey::InputDescriptions,
            "One-line command descriptions on menu rows",
        ),
        (
            ConfigKey::InputBadges,
            "Type marks — cmd, flag, folder — on menu rows",
        ),
        (ConfigKey::InputIcons, "An icon on each menu row"),
        (
            ConfigKey::InputArgumentHint,
            "The argument hint above the menu",
        ),
        (ConfigKey::InputCompactRows, "Denser menu rows"),
        (
            ConfigKey::AutosuggestionsPathsEnabled,
            "Suggest file and folder paths as you type",
        ),
        (
            ConfigKey::AutosuggestionsCommandsEnabled,
            "Suggest command names as you type",
        ),
        (
            ConfigKey::AutosuggestionsDelayMs,
            "Typing pause before a suggestion appears; 0 is immediate",
        ),
        (
            ConfigKey::RespectPanel,
            "Keep the drop-down below panels and docks",
        ),
        (
            ConfigKey::Layer,
            "The Wayland layer the surface sits on — next show",
        ),
        (
            ConfigKey::KeyboardMode,
            "How the surface takes keyboard focus — next show",
        ),
        (
            ConfigKey::PanelRailEnabled,
            "The rail of sections beside the pane",
        ),
        (
            ConfigKey::LeftRailEnabled,
            "The same rail on the pane's left",
        ),
    ];
    for (key, expected) in table {
        assert_eq!(drawer_description(key), expected, "{key:?}");
    }
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        assert_eq!(
            drawer_description(ConfigKey::Hotkey),
            "The global key that shows and hides the terminal"
        );
    }
    // The StartAtLogin variant loads on every OS, only macOS and
    // Windows host its row; the line is asserted on all targets.
    assert_eq!(
        drawer_description(ConfigKey::StartAtLogin),
        "Run at sign-in, hidden, ready to summon"
    );
}

#[test]
fn live_keys_carry_no_timing_and_no_caption_names_the_old_label() {
    for key in caption_keys() {
        let description = drawer_description(key);
        assert!(!description.is_empty(), "{key:?}");
        assert!(
            !description.contains("applies live"),
            "{key:?} still names the retired timing label: {description}"
        );
        match apply_timing(key) {
            // A live key's caption describes the field, never the
            // plumbing: none of the timing phrases may surface.
            ApplyTiming::Live => {
                let lowered = description.to_lowercase();
                for phrase in [
                    "live",
                    "new tab",
                    "next show",
                    "next trigger",
                    "next save",
                    "next spawn",
                    "next close",
                ] {
                    assert!(
                        !lowered.contains(phrase),
                        "{key:?} applies live yet its caption names timing: {description}"
                    );
                }
            }
            // The timing-where-it-surprises ruling: these two families
            // keep their scope in the caption. The NextTrigger keys'
            // phrasing is pinned exactly by the table test above.
            ApplyTiming::NewTab => assert!(
                lowered_timing_contains(&description, "new tab"),
                "{key:?} applies to new tabs only: {description}"
            ),
            ApplyTiming::NextShow => assert!(
                description.contains("next show"),
                "{key:?} applies at the next show: {description}"
            ),
            ApplyTiming::NextTrigger => {}
        }
    }
}

/// A lowercase substring probe, so the phrase check ignores case.
fn lowered_timing_contains(description: &str, phrase: &str) -> bool {
    description.to_lowercase().contains(phrase)
}

#[test]
fn the_extended_tier_s_row_carries_one_of_its_two_honest_states() {
    // The real XDG walk decides which state; the pin holds on either
    // machine. The default-profile trio's note is pinned exactly by
    // the table test.
    let caption = drawer_description(ConfigKey::AutosuggestionsCompletionsExtended);
    assert!(
        caption.contains("more commands — found at ") || caption == "not installed",
        "the caption is one of the two honest states: {caption}"
    );
}

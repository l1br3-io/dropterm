use super::*;
// --- the live-prompt gates (rich-input RI-3; the overlay lane's
// --- from suggest-overlay SO-7): unsure hides ---

fn live_gates() -> OverlayGates {
    OverlayGates {
        focused: true,
        no_foreground_child: true,
        at_bottom: true,
        prompt_detection: PromptDetection::Live,
    }
}

#[test]
fn every_gate_passing_makes_the_overlays_live() {
    assert!(overlays_live(&live_gates()));
}

#[test]
fn a_foreground_child_stands_the_overlays_aside() {
    let gates = OverlayGates {
        no_foreground_child: false,
        ..live_gates()
    };
    assert!(!overlays_live(&gates));
}

#[test]
fn an_unfocused_or_scrolled_view_stands_the_overlays_aside() {
    let unfocused = OverlayGates {
        focused: false,
        ..live_gates()
    };
    assert!(!overlays_live(&unfocused));

    let scrolled = OverlayGates {
        at_bottom: false,
        ..live_gates()
    };
    assert!(!overlays_live(&scrolled));
}

#[test]
fn an_unsure_prompt_hides_the_overlays() {
    // The default-hide ruling: a missed overlay costs richness, a
    // wrongly-shown overlay can insert into a program's input —
    // every other gate may hold, unsure alone stands the overlays
    // aside.
    let gates = OverlayGates {
        prompt_detection: PromptDetection::Unsure,
        ..live_gates()
    };
    assert!(!overlays_live(&gates));
}

// --- the segment carve (rich-input RI-8) ---

#[test]
fn the_carve_takes_the_last_segment_boundary() {
    // Through substitutions, pipes, and `;`-chains: the cursor's own
    // segment is what completes.
    assert_eq!(super::current_segment("git sta"), "git sta");
    assert_eq!(super::current_segment("cd a; gi"), "gi");
    assert_eq!(super::current_segment("git status | gr"), "gr");
    assert_eq!(super::current_segment("echo $(gi"), "gi");
    assert_eq!(super::current_segment("echo $(git sta"), "git sta");
    // Nested: the pipe inside the substitution splits the
    // substitution's own segment.
    assert_eq!(super::current_segment("echo $(git status | gr"), "gr");
    // The second char of `||` rides the first.
    assert_eq!(super::current_segment("a || b; gi"), "gi");
}

#[test]
fn quotes_and_escapes_never_split_a_segment() {
    // A boundary inside quotes or escaped is no boundary.
    assert_eq!(super::current_segment("echo \"a;b\" gi"), "echo \"a;b\" gi");
    assert_eq!(super::current_segment("echo 'a|b' | gr"), "gr");
    assert_eq!(super::current_segment("echo \\; gi"), "echo \\; gi");
    // A boundary after a closing quote still splits.
    assert_eq!(super::current_segment("echo \"x\"; gi"), "gi");
}

#[test]
fn the_seats_read_the_carved_segment() {
    // The mid-pipeline acceptance, seat-level: the pipe's right
    // side, the `;`-chain's tail, and the substitution's own line
    // are all command positions.
    assert!(super::is_command_position(super::current_segment(
        "git status | gr"
    )));
    assert!(super::is_command_position(super::current_segment(
        "cd a; gi"
    )));
    assert!(super::is_command_position(super::current_segment(
        "echo $(gi"
    )));
    // The specs scope reads the segment's own first word — without
    // the carve this would have read "echo".
    assert_eq!(
        super::completed_words(super::current_segment("echo $(git sta"))[0],
        "git"
    );
}

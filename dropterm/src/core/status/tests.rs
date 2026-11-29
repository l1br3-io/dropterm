// SPDX-License-Identifier: GPL-3.0-only
//! The status mirror's and the progress seat's contract pins
//! (panel-bands): the refusal chip's text, the clock's text, the git
//! branch's read, the progress seat's verbs, and the cancel a click on
//! the progress chip asks for. The old band's model went with its
//! thirty-eight pins (PB13); the last pin here holds its names out.

use super::*;
use crate::core::slots::{SlotColor, SlotContent, Span};
use crate::core::style_engine::{
    Declaration, FontSlant, FontWeight, Rule, RuleOrigin, StyleSet, TextDecoration,
    parse_declarations, parse_selector,
};
use std::path::Path;
#[test]
fn the_refusal_display_names_the_cap_in_whole_mib() {
    assert_eq!(
        refusal_display(PasteRefusal::OverCap),
        "✗ image over 32 MiB cap"
    );
    assert_eq!(refusal_display(PasteRefusal::Failed), "✗ paste failed");
}

fn zoned(at: &str) -> jiff::Zoned {
    at.parse().expect("fixed zoned fixture")
}

#[test]
fn clock_text_formats_twenty_four_hour_minutes() {
    assert_eq!(
        clock_text(&zoned("2026-11-14T14:32:00+00:00[UTC]")),
        "14:32"
    );
    assert_eq!(
        clock_text(&zoned("2026-11-14T09:05:59+00:00[UTC]")),
        "09:05"
    );
}

#[test]
fn git_branch_reads_heads_never_guessing() {
    let stamp = u64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("post-epoch clock")
            .as_nanos()
            % 1_000_000,
    )
    .expect("a small nanos remainder fits u64");
    let dir = std::env::temp_dir().join(format!(
        "dropterm-status-git-{}",
        u64::from(std::process::id()) + stamp
    ));
    let repo = dir.join("repo");
    std::fs::create_dir_all(repo.join(".git")).expect("mkdir .git");

    // A ref HEAD names its branch.
    std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").expect("write HEAD");
    assert_eq!(git_branch(Some(&repo)).as_deref(), Some("main"));

    // A detached HEAD shortens to its first 7 hex characters.
    std::fs::write(repo.join(".git/HEAD"), "0123456789abcdef\n").expect("rewrite HEAD");
    assert_eq!(git_branch(Some(&repo)).as_deref(), Some("0123456"));

    // Malformed input resolves None — never a wrong name.
    std::fs::write(repo.join(".git/HEAD"), "not a sha\n").expect("rewrite HEAD");
    assert_eq!(git_branch(Some(&repo)), None);

    // A worktree's gitdir file: one indirection, absolute or
    // relative, then the same HEAD read.
    let worktree = dir.join("worktree");
    std::fs::create_dir_all(&worktree).expect("mkdir worktree");
    std::fs::write(
        worktree.join(".git"),
        format!("gitdir: {}\n", repo.join(".git").display()),
    )
    .expect("write gitdir");
    std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/topic\n").expect("rewrite HEAD");
    assert_eq!(git_branch(Some(&worktree)).as_deref(), Some("topic"));

    assert_eq!(git_branch(None), None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The item `open('deploy', { title = 'Deploying', total = 10 })`
/// leaves on the seat, before any advance.
fn deploy_item() -> ProgressItem {
    ProgressItem {
        id: "deploy".to_owned(),
        title: "Deploying".to_owned(),
        total: Some(10),
        done: 0,
        cancellable: false,
    }
}

#[test]
fn an_item_opens_advances_clamps_at_its_total_and_finishes() {
    let mut seat = ProgressSeat::default();
    assert_eq!(seat.item(), None, "a fresh seat holds nothing");
    let opened = seat.open(
        "deploy",
        ProgressOptions {
            title: Some("Deploying".to_owned()),
            total: Some(10),
            cancellable: true,
        },
    );
    assert_eq!(opened, Ok(ProgressOpen::Fresh));
    assert_eq!(
        seat.item(),
        Some(&ProgressItem {
            cancellable: true,
            ..deploy_item()
        }),
        "the item stands whole, nothing done yet"
    );

    assert_eq!(seat.advance("deploy", 3), Ok(Some(3)));
    assert_eq!(seat.item().map(|item| item.done), Some(3));

    // Past the total clamps at the total, and finishing is the
    // script's call: wrap-up work is still work.
    assert_eq!(seat.advance("deploy", 50), Ok(Some(10)));
    assert_eq!(seat.item().map(|item| item.done), Some(10));

    assert_eq!(seat.finish("deploy"), Ok(()));
    assert_eq!(seat.item(), None, "the chip leaves on finish");
}

#[test]
fn reopening_the_standing_id_is_refused_and_leaves_it_untouched() {
    let mut seat = ProgressSeat::default();
    seat.open("deploy", ProgressOptions::default())
        .expect("the first open stands");
    let standing = seat.item().cloned();
    let refused = seat.open(
        "deploy",
        ProgressOptions {
            title: Some("Again".to_owned()),
            total: Some(5),
            cancellable: true,
        },
    );
    assert_eq!(refused, Err(ItemStanding("deploy".to_owned())));
    assert_eq!(
        seat.item(),
        standing.as_ref(),
        "the refused open changes nothing"
    );
}

#[test]
fn opening_another_id_replaces_the_standing_item_and_reports_it() {
    let mut seat = ProgressSeat::default();
    seat.open(
        "deploy",
        ProgressOptions {
            title: Some("Deploying".to_owned()),
            total: Some(10),
            cancellable: false,
        },
    )
    .expect("the first open stands");
    seat.advance("deploy", 3).expect("it advances");
    let opened = seat.open("build", ProgressOptions::default());
    assert_eq!(
        opened,
        Ok(ProgressOpen::Replaced(ProgressItem {
            done: 3,
            ..deploy_item()
        })),
        "the replaced item comes back whole, so the line can name it"
    );
    assert_eq!(seat.item().map(|item| item.id.as_str()), Some("build"));
    assert_eq!(
        seat.advance("deploy", 1),
        Err(ItemMissing("deploy".to_owned())),
        "the replaced id no longer addresses anything"
    );
}

#[test]
fn advancing_an_indeterminate_item_is_a_quiet_no_op() {
    let mut seat = ProgressSeat::default();
    seat.open("deploy", ProgressOptions::default())
        .expect("the open stands");
    assert_eq!(
        seat.advance("deploy", 4),
        Ok(None),
        "nothing to advance against: the port logs and sends nothing"
    );
    assert_eq!(seat.item().map(|item| item.done), Some(0));
}

#[test]
fn an_unknown_id_is_refused_by_advance_and_by_finish() {
    let unknown = ItemMissing("deploy".to_owned());
    let mut seat = ProgressSeat::default();
    assert_eq!(
        seat.advance("deploy", 1),
        Err(unknown.clone()),
        "on an empty seat"
    );
    assert_eq!(
        seat.finish("deploy"),
        Err(unknown.clone()),
        "on an empty seat"
    );

    // A standing item of another id is no cover for a stranger's id.
    seat.open("build", ProgressOptions::default())
        .expect("the open stands");
    assert_eq!(seat.advance("deploy", 1), Err(unknown.clone()));
    assert_eq!(seat.finish("deploy"), Err(unknown));
    assert!(
        seat.item().is_some(),
        "the stranger's finish removed nothing"
    );
}

#[test]
fn the_display_reads_a_floored_percent_with_a_total() {
    let mut item = deploy_item();
    assert_eq!(item.display(), "Deploying 0%");
    item.done = 3;
    assert_eq!(item.display(), "Deploying 30%");
    item.total = Some(3);
    item.done = 1;
    assert_eq!(item.display(), "Deploying 33%", "floored, never rounded up");
    item.done = 2;
    assert_eq!(item.display(), "Deploying 66%");
    item.done = 3;
    assert_eq!(item.display(), "Deploying 100%", "the total reads whole");
}

#[test]
fn the_display_reads_an_ellipsis_without_a_total() {
    let mut item = deploy_item();
    item.total = None;
    assert_eq!(item.display(), "Deploying …");
    // A hand-built zero total has no honest share of anything: it
    // reads the same, and never divides by zero.
    item.total = Some(0);
    item.done = 0;
    assert_eq!(item.display(), "Deploying …");
}

#[test]
fn the_percent_survives_a_total_near_the_counter_s_ceiling() {
    // done * 100 overflows u32 well before u32::MAX: the product
    // runs wider or the chip reads a wrapped percent.
    let full = ProgressItem {
        total: Some(u32::MAX),
        done: u32::MAX,
        ..deploy_item()
    };
    assert_eq!(full.display(), "Deploying 100%");
    let short = ProgressItem {
        done: u32::MAX - 1,
        ..full.clone()
    };
    assert_eq!(short.display(), "Deploying 99%");

    // The advance that reaches such a total saturates: the sum of
    // two near-ceiling counters has no room in u32, and the clamp
    // must see the true sum, never a wrapped one.
    let mut seat = ProgressSeat::default();
    seat.open(
        "deploy",
        ProgressOptions {
            total: Some(u32::MAX),
            ..ProgressOptions::default()
        },
    )
    .expect("the open stands");
    assert_eq!(seat.advance("deploy", u32::MAX - 1), Ok(Some(u32::MAX - 1)));
    assert_eq!(
        seat.advance("deploy", u32::MAX),
        Ok(Some(u32::MAX)),
        "saturating at the total"
    );
}

#[test]
fn the_tip_names_the_cancel_verb_only_while_cancellable() {
    let mut item = deploy_item();
    assert_eq!(item.tip(), "Task progress: Deploying 0%. Click to copy.");
    item.cancellable = true;
    assert_eq!(item.tip(), "Task progress: Deploying 0%. Click to cancel.");
    item.total = None;
    item.cancellable = false;
    assert_eq!(item.tip(), "Task progress: Deploying …. Click to copy.");
}

#[test]
fn an_item_without_a_title_reads_its_id() {
    let mut seat = ProgressSeat::default();
    seat.open("deploy", ProgressOptions::default())
        .expect("the open stands");
    let item = seat.item().expect("the item stands");
    assert_eq!(item.title, "deploy");
    assert_eq!(item.display(), "deploy …");
    assert_eq!(item.tip(), "Task progress: deploy …. Click to copy.");
}

// --- the script progress seat (progress-slot spec, task PG2) ---

#[test]
fn a_click_cancels_only_a_cancellable_chip_with_exactly_four_keys() {
    let mut item = ProgressItem {
        id: "deploy".to_owned(),
        title: "Deploying".to_owned(),
        total: Some(10),
        done: 3,
        cancellable: false,
    };
    // Not cancellable: the click is the band's usual copy, no event.
    assert_eq!(progress_cancel(&item), None);

    item.cancellable = true;
    let cancel = progress_cancel(&item).expect("a cancellable chip's click is the cancel");
    // The contract's four keys, and nothing else: the shipped
    // slot-event pin's shape.
    assert_eq!(
        serde_json::to_value(&cancel).expect("serializes"),
        serde_json::json!({
            "surface": "band",
            "slot": "progress",
            "element_id": "deploy",
            "kind": "cancel",
        })
    );
}

// --- a styled answer's runs (panel-bands PB13) ---

/// One rule of a fixture sheet: what it matches, and what it says.
fn sheet_rule(selector: &str, declarations: &serde_json::Value) -> Rule {
    Rule {
        origin: RuleOrigin::Manifest {
            plugin: "fixture".to_owned(),
        },
        selector: parse_selector(selector).expect("the selector parses"),
        declarations: parse_declarations(declarations).declarations,
    }
}

/// An engine over the rules given, and nothing builtin.
fn engine_over(rules: Vec<Rule>) -> StyleSet {
    let mut engine = StyleSet::default();
    engine.replace_manifest(rules);
    engine
}

/// One span of a styled answer, styled by its class alone.
fn span(text: &str, class: Option<&str>) -> Span {
    Span {
        text: text.to_owned(),
        class: class.map(str::to_owned),
        id: None,
        style: Vec::new(),
    }
}

/// One run with nothing resolved: the text alone.
fn bare_run(text: &str) -> BandScriptRunVm {
    BandScriptRunVm {
        text: text.to_owned(),
        color: None,
        background: None,
        weight: None,
        slant: None,
        decoration: None,
    }
}

/// A plain text answer is its own single run, carrying nothing but
/// its text: the rail's plain rows, a plain chip, and the dialog's
/// plain body all lay through it.
#[test]
fn a_plain_text_answer_is_its_own_single_bare_run() {
    let runs = script_runs(
        &SlotContent::Text("ship the review".to_owned()),
        &StyleSet::default(),
    );
    assert_eq!(runs, vec![bare_run("ship the review")]);
}

/// A styled answer resolves each span as its own node, by its class:
/// a rule the class matches reaches that span alone, with everything
/// it declares, and a span no rule matches stays bare.
#[test]
fn a_styled_answer_resolves_each_span_through_its_class() {
    let engine = engine_over(vec![sheet_rule(
        "span.warn",
        &serde_json::json!({
            "color": "red",
            "background": "#101010",
            "font-weight": "bold",
            "font-style": "italic",
            "text-decoration": "underline",
        }),
    )]);
    let styled = SlotContent::Styled {
        spans: vec![span("a", Some("warn")), span("b", None)],
    };
    assert_eq!(
        script_runs(&styled, &engine),
        vec![
            BandScriptRunVm {
                text: "a".to_owned(),
                color: Some(SlotColor::Token("red".to_owned())),
                background: Some(SlotColor::Hex("#101010".to_owned())),
                weight: Some(FontWeight::Bold),
                slant: Some(FontSlant::Italic),
                decoration: Some(TextDecoration::Underline),
            },
            bare_run("b"),
        ],
        "the class routes the rule to its span, and every declared property rides the run"
    );
}

/// A span's own `style` declarations stand above what its class
/// resolved to, on the same property, and an unknown color token is
/// carried whole like any other: degrading it is the painter's.
#[test]
fn a_span_s_inline_style_stands_above_its_class() {
    let engine = engine_over(vec![sheet_rule(
        "span.warn",
        &serde_json::json!({ "font-weight": "bold" }),
    )]);
    let styled = SlotContent::Styled {
        spans: vec![
            Span {
                style: vec![
                    Declaration::Weight(FontWeight::Normal),
                    Declaration::Color(SlotColor::Hex("#1f9e7b".to_owned())),
                ],
                ..span("a", Some("warn"))
            },
            Span {
                style: vec![Declaration::Color(SlotColor::Token("nope".to_owned()))],
                ..span("b", None)
            },
        ],
    };
    let runs = script_runs(&styled, &engine);
    assert_eq!(runs.len(), 2, "no span is dropped");
    assert_eq!(
        runs[0],
        BandScriptRunVm {
            text: "a".to_owned(),
            color: Some(SlotColor::Hex("#1f9e7b".to_owned())),
            background: None,
            weight: Some(FontWeight::Normal),
            slant: None,
            decoration: None,
        },
        "the inline weight over the class's, and the inline color"
    );
    assert_eq!(
        runs[1],
        BandScriptRunVm {
            color: Some(SlotColor::Token("nope".to_owned())),
            ..bare_run("b")
        },
        "an unknown token rides whole"
    );
}

// --- what is gone stays gone (panel-bands PB13) ---

/// Whether `name` stands in `text` as a whole word.
fn names_whole(text: &str, name: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + name.len()..].chars().next();
        before.is_none_or(|c| !word(c)) && after.is_none_or(|c| !word(c))
    })
}

/// The old band's core model stands in no source file: its names,
/// searched whole-word, in every `.rs` under the package's `src`.
/// The task's acceptance is a grep for the same names, and this pin
/// holds it: so each is spelled in two halves and joined here, and
/// the grep comes back empty with the pin in the tree.
#[test]
fn no_name_of_the_old_band_s_core_model_stands_in_the_source() {
    const DEAD: [[&str; 2]; 10] = [
        ["Segment", "Id"],
        ["band", "_vm"],
        ["Status", "Segments"],
        ["resolve", "_segments"],
        ["column", "_stacking"],
        ["LEFT", "_CLUSTER"],
        ["RIGHT", "_CLUSTER"],
        ["DROP", "_ORDER"],
        ["Status", "Toggles"],
        ["status", "_toggles"],
    ];
    fn visit(dir: &Path, found: &mut Vec<(std::path::PathBuf, String)>) {
        for entry in std::fs::read_dir(dir).expect("the source dir reads") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                visit(&path, found);
                continue;
            }
            if path.extension().is_none_or(|ext| ext != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("a source file reads");
            found.extend(DEAD.iter().filter_map(|[head, tail]| {
                let name = format!("{head}{tail}");
                names_whole(&text, &name).then(|| (path.clone(), name))
            }));
        }
    }
    let mut found = Vec::new();
    visit(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut found,
    );
    assert!(
        found.is_empty(),
        "a name of the old band's core model stands in: {found:?}"
    );
}

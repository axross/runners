//! each image's state and rows, and the header's Build Image for any image: on Windows the
//! runner image, on the Mac the Linux golden VM and the golden macOS VM.
//!
//! A case names its images by token: `w` is Windows' runner image, `l` the Mac's Linux golden
//! VM and `m` the golden macOS VM, with the state its check found after the colon.

use marshal_cli::agent::snapshot::Snapshot;
use marshal_view::{
    Action, BannerKind, Cause, Connection, Destination, HostWords, ImageCard, ImageState,
    ImageTone, Input, MACOS, Pending, PendingKind, Tab, View, WINDOWS, build,
};
use serde_json::{Value, json};

use crate::support::{at, list, load, now, patched};

const WINDOWS_LOG: &str = "%LOCALAPPDATA%\\marshal\\logs\\";
const MAC_LOG: &str = "~/Library/Logs/marshal/";
const BUILT: &str = "Built: 2 days ago";
const RUNNER: &str = "Runner: 2.338.2, released 9 days ago";
const GOLDEN_VM: &str = "VM: marshal-golden-g1-r2.338.2-20261102000000";
const MACOS_VM: &str = "VM: marshal-golden-macos-g1-r2.338.2-20261101000000";
const BASE: &str = "macOS base: published 2026-09-20, 45 days ago";
const TART_MISMATCH: &str = "mismatch (golden VM version 1 and image contract 2, CLI golden VM version 2 and image contract 3)";
const BUILD_ROW: &str = "Build: Build Image in the header builds it.";

fn lines(pairs: &[(&str, &str)]) -> Value {
    pairs
        .iter()
        .map(|(name, value)| json!({"name": name, "value": value}))
        .collect()
}

pub fn windows_image(contract: &str, built: &str, warning: Option<&str>) -> Value {
    let warnings: Vec<Value> = warning
        .map(|code| json!({"code": code, "days": 12}))
        .into_iter()
        .collect();
    json!({
        "name": "actions-runner:local",
        "lines": lines(&[
            ("image", "actions-runner:local"),
            ("image-contract", contract),
            ("image-built", built),
            ("runner", "2.338.2, released 9 days ago"),
        ]),
        "warnings": warnings,
    })
}

/// the Mac's Linux golden VM, with the contract its check found.
pub fn linux_vm(contract: &str, warning: Option<&str>) -> Value {
    let mut image = windows_image(contract, "2 days ago", warning);
    image["lines"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name": "golden-vm", "value": "marshal-golden-g1-r2.338.2-20261102000000"}));
    image
}

/// the golden macOS VM, with the version its check found and its build age, which an older agent does not report.
pub fn macos_vm(version: &str, warning: Option<&str>) -> Value {
    let warnings: Vec<Value> = warning
        .map(|code| json!({"code": code, "days": 8}))
        .into_iter()
        .collect();
    json!({
        "name": "golden macOS VM",
        "lines": lines(&[
            ("name", "marshal-golden-macos-g1-r2.338.2-20261101000000"),
            ("golden-vm-version", version),
            ("image-built", "2 days ago"),
            ("runner-version", "2.338.2, released 9 days ago"),
            ("base-published", "2026-09-20, 45 days ago"),
        ]),
        "warnings": warnings,
    })
}

/// the image a token names, as the agent lists it.
pub fn image(token: &str) -> Value {
    let (kind, state) = token.split_once(':').expect("kind:state");
    // a check that finds a problem still ages the image, so "+old" adds the age warning
    let (state, aged) = state
        .strip_suffix("+old")
        .map_or((state, false), |state| (state, true));
    let (verdict, warning) = match state {
        "old" => ("3", Some("image_old")),
        "packages" => ("3", Some("packages_old")),
        "missing" => ("missing", None),
        "mismatch" => ("mismatch (image 2, CLI 3)", None),
        "unchecked" => ("not checked", None),
        "unused" => ("not used, no Linux pool", None),
        _ => ("3", None),
    };
    let warning = if aged { Some("image_old") } else { warning };
    match kind {
        "w" => windows_image(verdict, "2 days ago", warning),
        // the Tart check words a mismatch as a pair of versions
        "l" if state == "mismatch" => linux_vm(TART_MISMATCH, warning),
        "l" => linux_vm(verdict, warning),
        _ => macos_vm(
            match state {
                "ok" | "old" => "1",
                "mismatch" => "mismatch (golden VM version 0, CLI 1)",
                "unused" => "not used, no macOS pool",
                other => other,
            },
            warning,
        ),
    }
}

/// the agent running, or with the latest build `outcome`, which names `vms` by the outcome
/// each has, as an agent that names the golden VMs does and an older one does not.
pub fn agent(outcome: &str, vms: &[(&str, &str)]) -> Value {
    // "failed/running" is an agent that was started again, and "failed/by_you" one stopped, with
    // the failed build still the latest
    let (outcome, then) = outcome.split_once('/').unwrap_or((outcome, ""));
    let mut agent = json!({"version": "0.1.0", "state": "running", "since": at(3, 40, 0)});
    if outcome.is_empty() {
        return agent;
    }
    let mut build = json!({"started": at(3, 43, 0), "outcome": outcome});
    if !vms.is_empty() {
        build["golden_vms"] = vms
            .iter()
            .map(|(name, outcome)| json!({"name": name, "outcome": outcome}))
            .collect();
    }
    agent["since"] = json!(at(3, 43, 0));
    agent["state"] = json!(if outcome == "building" {
        "building"
    } else {
        "stopped"
    });
    match outcome {
        "building" => {}
        "failed" => {
            build["finished"] = json!(at(3, 45, 41));
            agent["reason"] = json!({"code": "image_build_failed", "message": "the build failed"});
        }
        _ => agent["reason"] = json!({"code": "by_you", "message": "stopped by you"}),
    }
    agent["build"] = build;
    match then {
        "running" => {
            agent["state"] = json!("running");
            agent["reason"] = Value::Null;
        }
        "by_you" => agent["reason"] = json!({"code": "by_you", "message": "stopped by you"}),
        _ => {}
    }
    agent
}

pub fn snapshot(agent: Value, tokens: &[&str]) -> Snapshot {
    patched("running", |value| {
        value["agent"] = agent;
        value["images"] = tokens.iter().map(|token| image(token)).collect();
    })
}

fn view_of(snapshot: &Snapshot, words: HostWords) -> View {
    build(&Input::new(Connection::Connected, Some(snapshot), now()).words(words))
}

fn card_of(snapshot: &Snapshot, words: HostWords) -> ImageCard {
    (*list(&view_of(snapshot, words)).image_card).clone()
}

/// the blocks of the card as "label · state · Term: value | …".
fn shown(card: &ImageCard) -> Vec<String> {
    card.images
        .iter()
        .map(|image| {
            assert_eq!(
                (image.word, image.tone),
                (image.state.word(), image.state.tone())
            );
            let rows: Vec<String> = image
                .rows
                .iter()
                .map(|row| format!("{}: {}", row.term, row.value))
                .collect();
            format!("{} · {} · {}", image.label, image.word, rows.join(" | "))
        })
        .collect()
}

fn states(snapshot: &Snapshot, words: HostWords) -> Vec<ImageState> {
    card_of(snapshot, words)
        .images
        .iter()
        .map(|image| image.state)
        .collect()
}

/// a host, the latest build's outcome and the golden VMs it names, the images listed, and
/// whether the header offers Build Image.
type HeaderCase<'a> = (
    HostWords,
    &'a str,
    &'a [(&'a str, &'a str)],
    &'a [&'a str],
    bool,
);

fn offers_build(snapshot: &Snapshot, words: HostWords) -> bool {
    list(&view_of(snapshot, words))
        .header
        .controls
        .iter()
        .any(|control| control.action == Action::BuildImage)
}

#[test]
fn a_windows_image_is_in_the_first_state_that_applies() {
    let ready = format!("Ready · {BUILT} | Contract: 3 | {RUNNER}");
    let old = format!("Out of date · {BUILT} | Contract: 3 | {RUNNER}");
    let mismatch =
        format!("Does not match · {BUILT} | Contract: 2, and Marshal needs 3 | {RUNNER}");
    let unchecked = "Not checked · Check: Marshal checks the image when the runners start.";
    let failed = format!(
        "Build failed · Failed: today 03:45, after 2 min 41 s | Details: In the log in {WINDOWS_LOG}"
    );
    let cases = [
        ("", "w:ok", ready.clone()),
        ("", "w:old", old.clone()),
        ("", "w:packages", old),
        ("", "w:mismatch", mismatch.clone()),
        ("", "w:mismatch+old", mismatch),
        ("", "w:missing", format!("Not built · {BUILD_ROW}")),
        ("", "w:missing+old", format!("Not built · {BUILD_ROW}")),
        ("", "w:unchecked", unchecked.to_string()),
        ("", "w:unchecked+old", unchecked.to_string()),
        (
            "building",
            "w:missing",
            "Building · Started: today 03:43 | So far: 9 min 0 s".into(),
        ),
        ("failed", "w:mismatch", failed),
        ("cancelled", "w:ok", ready),
    ];
    for (outcome, token, expected) in cases {
        let card = card_of(&snapshot(agent(outcome, &[]), &[token]), WINDOWS);
        assert_eq!(
            shown(&card),
            [format!("actions-runner:local · {expected}")],
            "{token}"
        );
    }
}

#[test]
fn the_built_row_counts_days_without_a_time_and_says_unknown_without_an_age() {
    for (built, expected) in [
        ("0 days ago", "today"),
        ("1 days ago", "1 day ago"),
        ("2 days ago", "2 days ago"),
        ("unknown", "unknown"),
        ("last Tuesday", "unknown"),
    ] {
        let image = windows_image("3", built, None);
        let snapshot = patched("running", |value| value["images"] = json!([image]));
        assert_eq!(
            card_of(&snapshot, WINDOWS).images[0].rows[0].value,
            expected,
            "{built}"
        );
    }
}

#[test]
fn the_states_have_their_words_and_tones() {
    use ImageState::{
        BuildFailed, Building, DoesNotMatch, NotBuilt, NotChecked, NotUsed, OutOfDate, Ready,
    };
    let expected = [
        (Building, "Building", ImageTone::Busy),
        (BuildFailed, "Build failed", ImageTone::Error),
        (DoesNotMatch, "Does not match", ImageTone::Error),
        (NotBuilt, "Not built", ImageTone::Neutral),
        (NotUsed, "Not used", ImageTone::Neutral),
        (NotChecked, "Not checked", ImageTone::Neutral),
        (OutOfDate, "Out of date", ImageTone::Warning),
        (Ready, "Ready", ImageTone::Neutral),
    ];
    for (state, word, tone) in expected {
        assert_eq!((state.word(), state.tone()), (word, tone));
    }
}

#[test]
fn with_no_usable_configuration_each_host_shows_its_images_not_checked_and_says_why() {
    let card = card_of(&load("stopped_no_configuration"), WINDOWS);
    assert_eq!(card.title, "Runner image");
    assert_eq!(shown(&card), ["Image name not known · Not checked · "]);
    assert_eq!(
        card.note,
        Some("The image's name comes from config.toml, which Marshal cannot use now.")
    );
    let card = card_of(&load("stopped_invalid_configuration"), MACOS);
    assert_eq!(card.title, "Golden VMs");
    assert_eq!(
        shown(&card),
        [
            "Golden VM · Not checked · Check: Marshal checks the golden VM when the runners start.",
            "Golden macOS VM · Not checked · Check: Marshal checks the golden macOS VM when the runners start.",
        ]
    );
    assert_eq!(
        card.note,
        Some(
            "A golden VM's name comes from Marshal's version, the runner and the build time, not from config.toml."
        )
    );
    // an image check that has not run lists no image either, with no configuration to blame
    let card = card_of(&snapshot(agent("", &[]), &[]), WINDOWS);
    assert_eq!(shown(&card), ["Image name not known · Not checked · "]);
    assert_eq!(card.note, None);
}

#[test]
fn the_card_has_the_key_of_its_heading_which_the_jump_to_it_names() {
    let mut kinds = Vec::new();
    for words in [WINDOWS, MACOS] {
        for fixture in ["running", "build_cancelled"] {
            let view = view_of(&load(fixture), words);
            let card = &list(&view).image_card;
            assert_eq!(card.key, "image-card");
            let banners: Vec<_> = view
                .banners()
                .into_iter()
                .filter(|banner| {
                    matches!(
                        banner.kind,
                        BannerKind::ImageMayBeOutOfDate | BannerKind::BuildStopped
                    )
                })
                .collect();
            for banner in banners {
                let link = banner.link.as_ref().expect("a link");
                assert_eq!(
                    link.opens,
                    Destination::Jump {
                        tab: Tab::Pools,
                        target: card.key.to_string()
                    }
                );
                kinds.push(banner.kind);
            }
        }
    }
    // each kind was met, so that the loop above checked a link of each
    for kind in [BannerKind::ImageMayBeOutOfDate, BannerKind::BuildStopped] {
        assert!(kinds.contains(&kind), "no {kind:?} item was met");
    }
}

/// a snapshot of the `running` fixture with its leftovers replaced.
fn with_leftovers(leftovers: Value) -> Snapshot {
    patched("running", |value| value["leftovers"] = leftovers)
}

#[test]
fn the_leftovers_list_one_line_each_under_the_hosts_words() {
    let card = card_of(&load("leftover"), WINDOWS);
    let leftovers = card.leftovers.expect("the leftover container");
    assert_eq!(leftovers.heading, "Leftover containers");
    assert_eq!(
        leftovers.lines,
        ["site-1-20261104033907412: the next start removes it."]
    );

    let snapshot = with_leftovers(json!([
        {"kind": "vm_unconfigured_pool", "name": "old-1-20261103020000000"},
        {"kind": "vm", "name": "app-1-20261104033907412"},
    ]));
    let leftovers = card_of(&snapshot, MACOS)
        .leftovers
        .expect("the leftover VMs");
    assert_eq!(leftovers.heading, "Leftover VMs");
    assert_eq!(
        leftovers.lines,
        [
            "old-1-20261103020000000: from a pool no longer configured; macOS Runner Host says how to delete it.",
            "app-1-20261104033907412: the next start removes it.",
        ]
    );
}

#[test]
fn the_leftovers_are_on_the_card_beside_the_message_and_not_when_there_are_none() {
    // a deliberate double: the item or the state message names them too, and the card lists them
    let view = view_of(&load("leftover"), WINDOWS);
    assert!(
        view.banners()
            .iter()
            .any(|banner| banner.lines.iter().any(|line| line.contains("site-1-2026")))
    );
    assert!(list(&view).image_card.leftovers.is_some());
    assert_eq!(card_of(&load("running"), WINDOWS).leftovers, None);
    assert_eq!(card_of(&load("running"), MACOS).leftovers, None);
}

#[test]
fn a_leftover_name_that_looks_like_a_token_is_shown_without_it() {
    let secret = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";
    let snapshot = with_leftovers(json!([{"kind": "container", "name": secret}]));
    let leftovers = card_of(&snapshot, WINDOWS).leftovers.expect("a leftover");
    assert!(
        leftovers.lines.iter().all(|line| !line.contains(secret)),
        "{leftovers:?}"
    );
}

#[test]
fn the_linux_golden_vm_is_in_the_first_state_that_applies() {
    let rows = |verdict: &str| format!("{GOLDEN_VM} | {BUILT} | {verdict} | {RUNNER}");
    let mismatch = format!(
        "Does not match · {}",
        rows("Version: 1, and Marshal needs 2 | Contract: 2, and Marshal needs 3")
    );
    let unchecked = "Not checked · Check: Marshal checks the golden VM when the runners start.";
    let unused = "Not used · Use: No pool runs on Linux.";
    let cases = [
        ("l:ok", format!("Ready · {}", rows("Contract: 3"))),
        ("l:old", format!("Out of date · {}", rows("Contract: 3"))),
        ("l:mismatch", mismatch.clone()),
        ("l:mismatch+old", mismatch),
        ("l:missing", format!("Not built · {BUILD_ROW}")),
        ("l:missing+old", format!("Not built · {BUILD_ROW}")),
        ("l:unchecked", unchecked.to_string()),
        ("l:unchecked+old", unchecked.to_string()),
        ("l:unused", unused.to_string()),
        ("l:unused+old", unused.to_string()),
    ];
    for (token, expected) in cases {
        let card = card_of(&snapshot(agent("", &[]), &[token]), MACOS);
        assert_eq!(shown(&card), [format!("Golden VM · {expected}")], "{token}");
    }
}

#[test]
fn a_golden_vm_that_mismatches_in_its_version_or_both_says_which() {
    let both = "mismatch (golden VM version 1 and image contract 2, CLI golden VM version 2 and image contract 3)";
    let same = "mismatch (golden VM version 2 and image contract 2, CLI golden VM version 2 and image contract 3)";
    for (verdict, expected) in [
        (
            both,
            "Version: 1, and Marshal needs 2 | Contract: 2, and Marshal needs 3",
        ),
        (same, "Contract: 2, and Marshal needs 3"),
        (
            "mismatch (golden VM version 1, CLI 2)",
            "Version: 1, and Marshal needs 2",
        ),
        (
            "mismatch (something new)",
            "Contract: mismatch (something new)",
        ),
    ] {
        let snapshot = patched("running", |value| {
            value["images"] = json!([linux_vm(verdict, None)])
        });
        assert_eq!(
            shown(&card_of(&snapshot, MACOS)),
            [format!(
                "Golden VM · Does not match · {GOLDEN_VM} | {BUILT} | {expected} | {RUNNER}"
            )]
        );
    }
}

#[test]
fn the_golden_macos_vm_is_in_the_first_state_that_applies() {
    let rows =
        |version: &str| format!("{MACOS_VM} | {BUILT} | Version: {version} | {RUNNER} | {BASE}");
    let mismatch = format!("Does not match · {}", rows("0, and Marshal needs 1"));
    let unused = "Not used · Use: No pool runs on macOS.";
    let cases = [
        ("m:ok", format!("Ready · {}", rows("1"))),
        ("m:old", format!("Out of date · {}", rows("1"))),
        ("m:mismatch", mismatch.clone()),
        ("m:mismatch+old", mismatch),
        ("m:missing", format!("Not built · {BUILD_ROW}")),
        ("m:missing+old", format!("Not built · {BUILD_ROW}")),
        ("m:unused", unused.to_string()),
        ("m:unused+old", unused.to_string()),
    ];
    for (token, expected) in cases {
        let card = card_of(&snapshot(agent("", &[]), &["l:ok", token]), MACOS);
        assert_eq!(
            shown(&card)[1],
            format!("Golden macOS VM · {expected}"),
            "{token}"
        );
    }
}

#[test]
fn a_mac_with_linux_pools_only_or_macos_pools_only_has_the_other_golden_vm_not_used() {
    use ImageState::{NotUsed, Ready};
    let linux_only = snapshot(agent("", &[]), &["l:ok", "m:unused"]);
    assert_eq!(states(&linux_only, MACOS), [Ready, NotUsed]);
    let macos_only = snapshot(agent("", &[]), &["l:unused", "m:ok"]);
    assert_eq!(states(&macos_only, MACOS), [NotUsed, Ready]);
}

#[test]
fn a_build_is_on_the_golden_vms_the_agent_names_and_on_no_other() {
    use ImageState::{Building, Ready};
    let on =
        |vms: &[(&str, &str)]| states(&snapshot(agent("building", vms), &["l:ok", "m:ok"]), MACOS);
    let building = snapshot(
        agent("building", &[("actions-runner:local", "building")]),
        &["l:ok", "m:ok"],
    );
    assert_eq!(
        shown(&card_of(&building, MACOS))[0],
        "Golden VM · Building · Started: today 03:43 | So far: 9 min 0 s"
    );
    // the golden macOS VM waits behind the Linux one, and both are on the build
    assert_eq!(
        on(&[
            ("actions-runner:local", "building"),
            ("golden macOS VM", "building")
        ]),
        [Building, Building]
    );
    assert_eq!(
        on(&[
            ("actions-runner:local", "ready"),
            ("golden macOS VM", "building")
        ]),
        [Ready, Building]
    );
    assert_eq!(on(&[("golden macOS VM", "building")]), [Ready, Building]);
    assert_eq!(
        on(&[
            ("actions-runner:local", "ready"),
            ("golden macOS VM", "ready")
        ]),
        [Ready, Ready]
    );
    // a stop leaves the VM it ended and the one it never started in their checked states
    assert_eq!(
        on(&[
            ("actions-runner:local", "cancelled"),
            ("golden macOS VM", "not_started")
        ]),
        [Ready, Ready]
    );
}

#[test]
fn a_failed_golden_vm_build_is_on_the_vm_that_failed_with_the_hosts_log_folder() {
    let vms = [
        ("actions-runner:local", "ready"),
        ("golden macOS VM", "failed"),
    ];
    let card = card_of(&snapshot(agent("failed", &vms), &["l:ok", "m:ok"]), MACOS);
    assert_eq!(
        shown(&card)[1],
        format!(
            "Golden macOS VM · Build failed · Failed: today 03:45, after 2 min 41 s | Details: In the log in {MAC_LOG}"
        )
    );
    assert_eq!(card.images[0].state, ImageState::Ready);

    let vms = [("actions-runner:local", "failed")];
    let card = card_of(&snapshot(agent("failed", &vms), &["l:ok", "m:ok"]), MACOS);
    assert_eq!(
        shown(&card)[0],
        format!(
            "Golden VM · Build failed · Failed: today 03:45, after 2 min 41 s | Details: In the log in {MAC_LOG}"
        )
    );
    assert_eq!(card.images[1].state, ImageState::Ready);

    // a VM can fail while the build goes on to the next: the build has not finished, so there
    // is no time to say when it failed
    let vms = [
        ("actions-runner:local", "failed"),
        ("golden macOS VM", "building"),
    ];
    let card = card_of(&snapshot(agent("building", &vms), &["l:ok", "m:ok"]), MACOS);
    assert_eq!(
        shown(&card),
        [
            format!("Golden VM · Build failed · Details: In the log in {MAC_LOG}"),
            "Golden macOS VM · Building · Started: today 03:43 | So far: 9 min 0 s".to_string(),
        ]
    );
}

#[test]
fn an_agent_that_does_not_report_the_golden_macos_vms_build_age_reads_it_as_unknown_and_never_out_of_date()
 {
    let unaged = |outcome: &str| {
        let mut old = snapshot(agent(outcome, &[]), &["l:ok", "m:ok"]);
        old.images[1]
            .lines
            .retain(|line| line.name != "image-built");
        old
    };
    let card = card_of(&unaged(""), MACOS);
    assert_eq!(
        shown(&card)[1],
        format!(
            "Golden macOS VM · Ready · {MACOS_VM} | Built: unknown | Version: 1 | {RUNNER} | {BASE}"
        )
    );
    // it names no golden VMs, so the build is the first image's, as it was
    for (outcome, first) in [
        ("building", ImageState::Building),
        ("failed", ImageState::BuildFailed),
    ] {
        assert_eq!(
            states(&unaged(outcome), MACOS),
            [first, ImageState::Ready],
            "{outcome}"
        );
    }
}

#[test]
fn in_the_gap_before_the_agent_reports_the_build_the_app_chose_only_the_first_image_shows_building()
{
    // the build before still names its golden VMs, and the agent has not reported this one's
    let vms = [
        ("actions-runner:local", "ready"),
        ("golden macOS VM", "ready"),
    ];
    let snapshot = snapshot(agent("ready", &vms), &["l:ok", "m:ok"]);
    let pending = Pending {
        kind: PendingKind::Build,
        since_ms: at(3, 51, 0),
    };
    let input = Input::new(Connection::Connected, Some(&snapshot), now()).words(MACOS);
    let view = build(&input.pending(Some(pending)));
    let states: Vec<_> = list(&view)
        .image_card
        .images
        .iter()
        .map(|image| image.state)
        .collect();
    assert_eq!(states, [ImageState::Building, ImageState::Ready]);
}

#[test]
fn the_header_offers_build_image_for_any_image_that_needs_one_and_for_no_other() {
    let linux_failed = [("actions-runner:local", "failed")];
    let macos_failed = [
        ("actions-runner:local", "ready"),
        ("golden macOS VM", "failed"),
    ];
    let cases: &[HeaderCase] = &[
        (WINDOWS, "", &[], &["w:missing"], true),
        (WINDOWS, "", &[], &["w:mismatch"], true),
        (WINDOWS, "", &[], &["w:old"], true),
        (WINDOWS, "", &[], &["w:packages"], true),
        (WINDOWS, "failed", &[], &["w:ok"], true),
        (WINDOWS, "", &[], &["w:ok"], false),
        (WINDOWS, "", &[], &["w:unchecked"], false),
        (WINDOWS, "", &[], &[], false),
        (MACOS, "", &[], &["l:missing", "m:ok"], true),
        (MACOS, "", &[], &["l:mismatch", "m:ok"], true),
        (MACOS, "", &[], &["l:old", "m:ok"], true),
        (MACOS, "failed", &linux_failed, &["l:ok", "m:ok"], true),
        (MACOS, "", &[], &["l:ok", "m:ok"], false),
        (MACOS, "", &[], &["l:unused", "m:ok"], false),
        (MACOS, "", &[], &["l:unchecked", "m:ok"], false),
        (MACOS, "", &[], &["l:ok", "m:missing"], true),
        (MACOS, "", &[], &["l:ok", "m:mismatch"], true),
        (MACOS, "", &[], &["l:ok", "m:old"], true),
        (MACOS, "failed", &macos_failed, &["l:ok", "m:ok"], true),
        (MACOS, "", &[], &["l:ok", "m:unused"], false),
        (MACOS, "", &[], &[], false),
        // a golden VM that is not used does not hide the other's need
        (MACOS, "", &[], &["l:unused", "m:missing"], true),
        (MACOS, "", &[], &["l:old", "m:unused"], true),
        // a build that was stopped or finished leaves the checked states to decide
        (WINDOWS, "cancelled", &[], &["w:ok"], false),
        (WINDOWS, "ready", &[], &["w:ok"], false),
        (MACOS, "cancelled", &[], &["l:ok", "m:ok"], false),
        // the latest build failed, whether the agent was started again or stopped by you: the
        // failed build's own state offers it, with no stop for a failed build
        (WINDOWS, "failed/running", &[], &["w:ok"], true),
        (WINDOWS, "failed/by_you", &[], &["w:ok"], true),
        (
            MACOS,
            "failed/running",
            &macos_failed,
            &["l:ok", "m:ok"],
            true,
        ),
        (
            MACOS,
            "failed/by_you",
            &macos_failed,
            &["l:ok", "m:ok"],
            true,
        ),
        // while a build runs the offer is as it was
        (WINDOWS, "building", &[], &["w:ok"], true),
        (MACOS, "building", &[], &["l:ok", "m:ok"], true),
    ];
    for &(words, outcome, vms, tokens, offered) in cases {
        let snapshot = snapshot(agent(outcome, vms), tokens);
        assert_eq!(
            offers_build(&snapshot, words),
            offered,
            "{tokens:?} after {outcome:?}"
        );
    }
}

#[test]
fn a_build_is_on_the_images_the_host_builds_even_when_the_snapshot_lists_none() {
    use ImageState::{BuildFailed, Building, NotChecked};
    fn named(linux: &'static str, macos: &'static str) -> [(&'static str, &'static str); 2] {
        [("actions-runner:local", linux), ("golden macOS VM", macos)]
    }
    let windows = |outcome: &str| shown(&card_of(&snapshot(agent(outcome, &[]), &[]), WINDOWS));
    assert_eq!(
        windows("building"),
        ["Image name not known · Building · Started: today 03:43 | So far: 9 min 0 s"]
    );
    assert_eq!(
        windows("failed"),
        [format!(
            "Image name not known · Build failed · Failed: today 03:45, after 2 min 41 s | Details: In the log in {WINDOWS_LOG}"
        )]
    );
    let on =
        |outcome: &str, vms: &[(&str, &str)]| states(&snapshot(agent(outcome, vms), &[]), MACOS);
    assert_eq!(
        on("building", &named("building", "building")),
        [Building, Building]
    );
    assert_eq!(
        on("building", &named("ready", "building")),
        [NotChecked, Building]
    );
    assert_eq!(
        on("failed", &named("ready", "failed")),
        [NotChecked, BuildFailed]
    );
    assert_eq!(
        on("failed", &named("failed", "not_started")),
        [BuildFailed, NotChecked]
    );
    // an agent that names no golden VMs builds the first
    assert_eq!(on("building", &[]), [Building, NotChecked]);
    assert_eq!(on("failed", &[]), [BuildFailed, NotChecked]);
    let card = card_of(
        &snapshot(agent("failed", &named("ready", "failed")), &[]),
        MACOS,
    );
    assert_eq!(card.images[1].label, "Golden macOS VM");
    assert_eq!(
        card.images[1].rows[1].value,
        format!("In the log in {MAC_LOG}")
    );
}

#[test]
fn a_stale_list_of_a_running_build_still_offers_build_image_for_an_image_that_needs_one() {
    let lost = Connection::LostContact {
        last_heard_ms: at(3, 51, 0),
        cause: Cause::Dropped,
    };
    for (connection, token, offered) in [
        (lost, "w:missing", true),
        (lost, "w:mismatch", true),
        (lost, "w:old", true),
        (lost, "w:ok", false),
        (Connection::Quitting, "w:missing", true),
        (Connection::Quitting, "w:ok", false),
    ] {
        let snapshot = snapshot(agent("building", &[]), &[token]);
        let view = build(&Input::new(connection, Some(&snapshot), now()));
        let found = list(&view)
            .header
            .controls
            .iter()
            .any(|control| control.action == Action::BuildImage);
        assert_eq!(found, offered, "{token} while {connection:?}");
    }
}

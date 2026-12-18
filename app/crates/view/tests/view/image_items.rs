//! the region's items about the images: one for each image that does not match Marshal, is out
//! of date or may be, and the one after a stopped build. They are on every tab, in the image
//! order, with the link Show the image and no action, and each is said once while it shows.
//!
//! A case names its images by token, as the image card's tests do: `w` is Windows' runner image,
//! `l` the Mac's Linux golden VM and `m` the golden macOS VM, with the state its check found.

use marshal_cli::agent::snapshot::Snapshot;
use marshal_view::{
    Announcer, Banner, BannerKind, Cause, Connection, Destination, HostWords, Input, MACOS, Tab,
    Tone, View, WINDOWS, build,
};
use serde_json::{Value, json};

use crate::images::{agent, image, linux_vm, macos_vm, snapshot, windows_image};
use crate::support::{at, calm_running, list, load, now, patched};

/// the images a case lists, by token.
type Tokens<'a> = &'a [&'a str];

/// the items a case expects, each as its kind, tone and heading.
type Items<'a> = &'a [(BannerKind, Tone, &'a str)];

/// the golden VMs a build names, each with its outcome.
type Vms<'a> = &'a [(&'a str, &'a str)];

const STEP_STOPPED: &str = "Choose Build Image to build it again.";
const STEP_OUT_OF_DATE: &str =
    "It still runs jobs. To build it again, stop the runners, then choose Build Image.";
const STEP_MISMATCH: &str = "Stop the runners, then choose Build Image.";
const GOLDEN_VM: &str = "actions-runner:local";
const GOLDEN_MACOS_VM: &str = "golden macOS VM";

fn view_of(snapshot: &Snapshot, words: HostWords) -> View {
    build(&Input::new(Connection::Connected, Some(snapshot), now()).words(words))
}

/// whether `kind` is one of the image items, which the stopped build's item follows.
fn is_image_item(kind: BannerKind) -> bool {
    matches!(
        kind,
        BannerKind::ImageDoesNotMatch
            | BannerKind::ImageOutOfDate
            | BannerKind::ImageMayBeOutOfDate
    )
}

/// the image items of the region, in its order.
fn image_items(view: &View) -> Vec<Banner> {
    list(view)
        .region
        .items
        .iter()
        .filter(|item| is_image_item(item.kind))
        .cloned()
        .collect()
}

/// the stopped build's item, if the region has one.
fn stopped_build(view: &View) -> Option<Banner> {
    list(view)
        .region
        .items
        .iter()
        .find(|item| item.kind == BannerKind::BuildStopped)
        .cloned()
}

/// the one image item the images give.
#[track_caller]
fn the_item(snapshot: &Snapshot, words: HostWords) -> Banner {
    let mut items = image_items(&view_of(snapshot, words));
    assert_eq!(items.len(), 1, "{items:?}");
    items.remove(0)
}

/// the images' items as (kind, tone, heading), in the region's order.
fn headings(snapshot: &Snapshot, words: HostWords) -> Vec<(BannerKind, Tone, String)> {
    image_items(&view_of(snapshot, words))
        .into_iter()
        .map(|item| (item.kind, item.tone, item.heading))
        .collect()
}

/// the agent stopped by the user, as a build that ended leaves it.
fn stopped() -> Value {
    agent("ready", &[])
}

/// the agent stopped by the user while a build was stopped, which ended just before the stop,
/// with the golden VMs `vms` as the build names them.
fn cancelled(vms: &[(&str, &str)]) -> Value {
    let mut cancelled = agent("cancelled", vms);
    cancelled["build"]["finished"] = cancelled["since"].clone();
    cancelled
}

/// `image` with the warnings `warnings`.
fn warned(mut image: Value, warnings: Value) -> Value {
    image["warnings"] = warnings;
    image
}

fn with_images(agent: Value, images: Vec<Value>) -> Snapshot {
    patched("running", |value| {
        value["agent"] = agent;
        value["images"] = Value::Array(images);
    })
}

/// the link every image item has: it selects Pools and moves focus to the card's heading, whose
/// key the card gives.
#[track_caller]
fn assert_shows_the_image(item: &Banner, card_key: &str) {
    let link = item.link.as_ref().expect("a link");
    assert_eq!(link.label, "Show the image", "{item:?}");
    assert_eq!(
        link.opens,
        Destination::Jump {
            tab: Tab::Pools,
            target: card_key.to_string()
        },
        "{item:?}"
    );
}

#[track_caller]
fn assert_plain(item: &Banner) {
    assert_shows_the_image(item, "image-card");
    assert!(item.action.is_none(), "{item:?}");
    assert_eq!(item.tone_word, item.tone.word());
}

#[test]
fn an_image_that_does_not_match_is_an_error_that_says_what_it_has_and_what_marshal_needs() {
    let both = "It has golden VM version 1 and image contract 2, and Marshal needs golden VM version 2 and image contract 3.";
    let cases = [
        (
            WINDOWS,
            "w:mismatch",
            "The runner image does not match Marshal",
            "It has image contract 2, and Marshal needs image contract 3.",
        ),
        (
            MACOS,
            "l:mismatch",
            "The golden VM does not match Marshal",
            both,
        ),
        (
            MACOS,
            "m:mismatch",
            "The golden macOS VM does not match Marshal",
            "It has golden VM version 0, and Marshal needs version 1.",
        ),
    ];
    for (words, token, heading, line) in cases {
        for (agent, step) in [(agent("", &[]), STEP_MISMATCH), (stopped(), STEP_STOPPED)] {
            let item = the_item(&snapshot(agent, &[token]), words);
            assert_eq!(
                (item.kind, item.tone, item.heading.as_str()),
                (BannerKind::ImageDoesNotMatch, Tone::Error, heading),
                "{token}"
            );
            assert_eq!(item.tone_word, "Error: ");
            assert_eq!(item.lines, [line, step], "{token}");
            assert_plain(&item);
        }
    }
}

#[test]
fn a_mismatch_gives_both_parts_of_a_golden_vm_even_where_one_matches_and_a_verdict_it_cannot_read_as_found()
 {
    let same = "mismatch (golden VM version 2 and image contract 2, CLI golden VM version 2 and image contract 3)";
    let cases = [
        (
            linux_vm(same, None),
            "It has golden VM version 2 and image contract 2, and Marshal needs golden VM version 2 and image contract 3.",
        ),
        (
            windows_image("mismatch (image malformed, CLI 3)", "2 days ago", None),
            "It has image contract malformed, and Marshal needs image contract 3.",
        ),
        (
            windows_image("mismatch (something new)", "2 days ago", None),
            "Its check found: mismatch (something new).",
        ),
        (
            windows_image("mismatch", "2 days ago", None),
            "Its check found: mismatch.",
        ),
    ];
    for (image, line) in cases {
        let words = if image["lines"].to_string().contains("golden-vm") {
            MACOS
        } else {
            WINDOWS
        };
        let item = the_item(&with_images(stopped(), vec![image.clone()]), words);
        assert_eq!(item.kind, BannerKind::ImageDoesNotMatch);
        assert_eq!(item.lines, [line, STEP_STOPPED], "{image}");
    }
}

#[test]
fn a_mismatch_lists_the_images_warnings_between_what_it_has_and_the_step() {
    let item = the_item(&snapshot(agent("", &[]), &["w:mismatch+old"]), WINDOWS);
    assert_eq!(
        item.lines,
        [
            "It has image contract 2, and Marshal needs image contract 3.",
            "The image is 12 days old and should be rebuilt.",
            STEP_MISMATCH
        ]
    );
}

#[test]
fn an_image_that_is_out_of_date_lists_its_warnings_and_the_step_of_the_state() {
    let cases = [
        (
            WINDOWS,
            "w:old",
            "The runner image is out of date",
            "The image is 12 days old and should be rebuilt.",
        ),
        (
            WINDOWS,
            "w:packages",
            "The runner image is out of date",
            "The image's operating-system packages are 12 days old; build the image again.",
        ),
        (
            MACOS,
            "l:old",
            "The golden VM is out of date",
            "The golden VM is 12 days old and should be rebuilt.",
        ),
        (
            MACOS,
            "m:old",
            "The golden macOS VM is out of date",
            "The golden macOS VM is 8 days old and should be rebuilt.",
        ),
    ];
    for (words, token, heading, sentence) in cases {
        for (agent, step) in [
            (agent("", &[]), STEP_OUT_OF_DATE),
            (stopped(), STEP_STOPPED),
        ] {
            let item = the_item(&snapshot(agent, &[token]), words);
            assert_eq!(
                (item.kind, item.tone, item.heading.as_str()),
                (BannerKind::ImageOutOfDate, Tone::Warning, heading),
                "{token}"
            );
            assert_eq!(item.tone_word, "Warning: ");
            assert_eq!(item.lines, [sentence, step], "{token}");
            assert_plain(&item);
        }
    }
}

#[test]
fn every_warning_of_an_out_of_date_image_is_a_sentence_in_the_agents_order() {
    let image = warned(
        windows_image("3", "2 days ago", None),
        json!([
            {"code": "runner_old", "days": 21, "version": "2.337.0"},
            {"code": "image_old", "days": 12},
            {"code": "something_new", "days": 1},
            {"code": "not_built_by_marshal"}
        ]),
    );
    let item = the_item(&with_images(agent("", &[]), vec![image]), WINDOWS);
    assert_eq!(item.kind, BannerKind::ImageOutOfDate);
    assert_eq!(
        item.lines,
        [
            "Runner 2.337.0 was released 21 days ago and never updates itself; update Marshal to get a newer runner, then build the image again before GitHub stops sending jobs to it.",
            "The image is 12 days old and should be rebuilt.",
            "The image was not built by Marshal, so its build age is unknown.",
            STEP_OUT_OF_DATE
        ]
    );
}

#[test]
fn an_image_with_only_other_warnings_may_be_out_of_date_and_has_no_step() {
    let cases = [
        (WINDOWS, "w:ok", "The runner image may be out of date"),
        (MACOS, "l:ok", "The golden VM may be out of date"),
        (MACOS, "m:ok", "The golden macOS VM may be out of date"),
    ];
    for (words, token, heading) in cases {
        let mut image = image(token);
        image["warnings"] = json!([
            {"code": "runner_may_be_newer", "days": 9, "version": "2.338.2"},
            {"code": "not_built_by_marshal"}
        ]);
        for agent in [agent("", &[]), stopped()] {
            let item = the_item(&with_images(agent, vec![image.clone()]), words);
            assert_eq!(
                (item.kind, item.tone, item.heading.as_str()),
                (BannerKind::ImageMayBeOutOfDate, Tone::Warning, heading),
                "{token}"
            );
            assert_eq!(item.lines.len(), 2, "no step: {:?}", item.lines);
            assert!(item.lines[0].starts_with("Runner 2.338.2 was released 9 days ago"));
            assert_plain(&item);
        }
    }
}

#[test]
fn the_golden_macos_vms_runner_and_base_warnings_alone_say_it_may_be_out_of_date() {
    let image = warned(
        macos_vm("1", None),
        json!([{"code": "runner_age_unknown"}, {"code": "base_old", "days": 45}]),
    );
    let item = the_item(&with_images(agent("", &[]), vec![image]), MACOS);
    assert_eq!(item.heading, "The golden macOS VM may be out of date");
    assert_eq!(
        item.lines,
        [
            "The golden macOS VM's runner has no known release date, so its age is unknown.",
            "The golden macOS VM's macOS base was published 45 days ago; update Marshal to get a newer base, then build the golden macOS VM again."
        ]
    );
}

#[test]
fn a_warning_code_the_app_does_not_know_says_nothing_so_an_image_with_only_those_has_no_item() {
    let only = warned(
        windows_image("3", "2 days ago", None),
        json!([{"code": "something_new", "days": 3}, {"code": "another_new"}]),
    );
    let view = view_of(&with_images(agent("", &[]), vec![only]), WINDOWS);
    assert!(image_items(&view).is_empty());
    let beside = warned(
        windows_image("3", "2 days ago", None),
        json!([{"code": "something_new"}, {"code": "runner_age_unknown"}]),
    );
    let item = the_item(&with_images(agent("", &[]), vec![beside]), WINDOWS);
    assert_eq!(
        item.lines,
        ["The image's runner has no known release date, so its age is unknown."]
    );
}

#[test]
fn each_warning_is_a_sentence_with_a_capital_about_the_image_of_its_host() {
    // a runner's version and age, a golden VM's name and a host's word for what it runs
    let runner = json!({"days": 21, "version": "2.337.0"});
    let cases: [(&str, Value, [&str; 3]); 5] = [
        (
            "not_built_by_marshal",
            json!({}),
            [
                "The image was not built by Marshal, so its build age is unknown.",
                "The golden VM was not built by Marshal, so its build age is unknown.",
                "The golden macOS VM was not built by Marshal, so its build age is unknown.",
            ],
        ),
        (
            "runner_old",
            runner.clone(),
            [
                "Runner 2.337.0 was released 21 days ago and never updates itself; update Marshal to get a newer runner, then build the image again before GitHub stops sending jobs to it.",
                "Runner 2.337.0 was released 21 days ago and never updates itself; update Marshal to get a newer runner, then build the golden VM again before GitHub stops sending jobs to it.",
                "Runner 2.337.0 was released 21 days ago and never updates itself; update Marshal to get a newer runner, then build the golden macOS VM again before GitHub stops sending jobs to it.",
            ],
        ),
        (
            "runner_may_be_newer",
            runner,
            [
                "Runner 2.337.0 was released 21 days ago, and a newer runner may exist.",
                "Runner 2.337.0 was released 21 days ago, and a newer runner may exist.",
                "Runner 2.337.0 was released 21 days ago, and a newer runner may exist.",
            ],
        ),
        (
            "runner_age_unknown",
            json!({}),
            [
                "The image's runner has no known release date, so its age is unknown.",
                "The golden VM's runner has no known release date, so its age is unknown.",
                "The golden macOS VM's runner has no known release date, so its age is unknown.",
            ],
        ),
        (
            "base_old",
            json!({"days": 45}),
            [
                "The image's macOS base was published 45 days ago; update Marshal to get a newer base, then build the image again.",
                "The golden VM's macOS base was published 45 days ago; update Marshal to get a newer base, then build the golden VM again.",
                "The golden macOS VM's macOS base was published 45 days ago; update Marshal to get a newer base, then build the golden macOS VM again.",
            ],
        ),
    ];
    for (code, mut warning, [windows, golden_vm, golden_macos_vm]) in cases {
        warning["code"] = code.into();
        let images = [
            (WINDOWS, windows_image("3", "2 days ago", None), windows),
            (MACOS, linux_vm("3", None), golden_vm),
            (MACOS, macos_vm("1", None), golden_macos_vm),
        ];
        for (words, image, expected) in images {
            let image = warned(image, json!([warning]));
            let item = the_item(&with_images(agent("", &[]), vec![image]), words);
            assert_eq!(item.kind, BannerKind::ImageMayBeOutOfDate, "{code}");
            assert_eq!(item.lines, [expected], "{code}");
        }
    }
    // a runner whose version the agent does not give is "the runner"
    let image = warned(
        windows_image("3", "2 days ago", None),
        json!([{"code": "runner_may_be_newer", "days": 9}]),
    );
    let item = the_item(&with_images(agent("", &[]), vec![image]), WINDOWS);
    assert_eq!(
        item.lines,
        ["The runner was released 9 days ago, and a newer runner may exist."]
    );
}

#[test]
fn an_image_that_is_missing_not_used_or_ready_without_warnings_has_no_item() {
    let cases = [
        (WINDOWS, vec!["w:missing"]),
        (WINDOWS, vec!["w:missing+old"]),
        (WINDOWS, vec!["w:ok"]),
        (MACOS, vec!["l:missing", "m:missing"]),
        (MACOS, vec!["l:unused", "m:unused"]),
        (MACOS, vec!["l:ok", "m:unused"]),
        (MACOS, vec!["l:unused", "m:ok"]),
    ];
    for (words, tokens) in cases {
        for agent in [agent("", &[]), stopped()] {
            let view = view_of(&snapshot(agent, &tokens), words);
            assert!(image_items(&view).is_empty(), "{tokens:?}");
        }
    }
    // an agent that lists no image has none either
    let view = view_of(&snapshot(agent("", &[]), &[]), WINDOWS);
    assert!(image_items(&view).is_empty());
}

#[test]
fn a_warning_of_an_image_that_was_not_checked_is_still_said() {
    let item = the_item(&snapshot(agent("", &[]), &["w:unchecked+old"]), WINDOWS);
    assert_eq!(item.kind, BannerKind::ImageMayBeOutOfDate);
    assert_eq!(
        item.lines,
        ["The image is 12 days old and should be rebuilt."]
    );
}

#[test]
fn an_extra_windows_image_the_app_does_not_know_goes_by_its_name() {
    let mut extra = image("w:old");
    extra["name"] = "actions-runner:extra".into();
    let snapshot = with_images(agent("", &[]), vec![image("w:ok"), extra]);
    let items = image_items(&view_of(&snapshot, WINDOWS));
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].heading, "actions-runner:extra is out of date");
    assert_eq!(
        items[0].lines,
        [
            "The actions-runner:extra is 12 days old and should be rebuilt.",
            STEP_OUT_OF_DATE
        ]
    );
}

#[test]
fn the_two_golden_vms_each_have_one_item_in_the_agents_order() {
    let cases: [(Tokens, Items); 4] = [
        (
            &["l:old", "m:old"],
            &[
                (
                    BannerKind::ImageOutOfDate,
                    Tone::Warning,
                    "The golden VM is out of date",
                ),
                (
                    BannerKind::ImageOutOfDate,
                    Tone::Warning,
                    "The golden macOS VM is out of date",
                ),
            ],
        ),
        // an error comes before a warning, as the region orders its tones
        (
            &["l:old", "m:mismatch"],
            &[
                (
                    BannerKind::ImageDoesNotMatch,
                    Tone::Error,
                    "The golden macOS VM does not match Marshal",
                ),
                (
                    BannerKind::ImageOutOfDate,
                    Tone::Warning,
                    "The golden VM is out of date",
                ),
            ],
        ),
        (
            &["l:mismatch", "m:mismatch"],
            &[
                (
                    BannerKind::ImageDoesNotMatch,
                    Tone::Error,
                    "The golden VM does not match Marshal",
                ),
                (
                    BannerKind::ImageDoesNotMatch,
                    Tone::Error,
                    "The golden macOS VM does not match Marshal",
                ),
            ],
        ),
        (
            &["l:ok", "m:old"],
            &[(
                BannerKind::ImageOutOfDate,
                Tone::Warning,
                "The golden macOS VM is out of date",
            )],
        ),
    ];
    for (tokens, expected) in cases {
        let expected: Vec<_> = expected
            .iter()
            .map(|(kind, tone, heading)| (*kind, *tone, heading.to_string()))
            .collect();
        for agent in [agent("", &[]), stopped()] {
            assert_eq!(
                headings(&snapshot(agent, tokens), MACOS),
                expected,
                "{tokens:?}"
            );
        }
    }
}

#[test]
fn a_build_hides_the_item_of_the_image_it_is_on_and_no_other() {
    // Windows' one image, and a build that does not name its images
    let building = snapshot(agent("building", &[]), &["w:old"]);
    assert!(image_items(&view_of(&building, WINDOWS)).is_empty());
    let building = snapshot(agent("building", &[]), &["l:old", "m:old"]);
    let items = image_items(&view_of(&building, MACOS));
    assert_eq!(
        items
            .iter()
            .map(|item| item.heading.as_str())
            .collect::<Vec<_>>(),
        ["The golden macOS VM is out of date"],
        "an agent that does not name the golden VMs builds the first"
    );
    // a build that names them
    let cases: [(Vms, &[&str]); 4] = [
        (
            &[(GOLDEN_VM, "building"), (GOLDEN_MACOS_VM, "building")],
            &[],
        ),
        (
            &[(GOLDEN_VM, "ready"), (GOLDEN_MACOS_VM, "building")],
            &["The golden VM is out of date"],
        ),
        (
            &[(GOLDEN_VM, "building"), (GOLDEN_MACOS_VM, "not_started")],
            &["The golden macOS VM is out of date"],
        ),
        (
            &[(GOLDEN_MACOS_VM, "building")],
            &["The golden VM is out of date"],
        ),
    ];
    for (vms, expected) in cases {
        let snapshot = snapshot(agent("building", vms), &["l:old", "m:old"]);
        let items = image_items(&view_of(&snapshot, MACOS));
        let shown: Vec<&str> = items.iter().map(|item| item.heading.as_str()).collect();
        assert_eq!(shown, expected, "{vms:?}");
        // one the build has finished keeps its item until the agent checks it again
        for item in &items {
            assert_eq!(item.lines.last().map(String::as_str), Some(STEP_STOPPED));
        }
    }
}

#[test]
fn a_build_that_failed_leaves_the_images_item_to_its_check() {
    let failed = snapshot(agent("failed", &[]), &["w:old"]);
    let item = the_item(&failed, WINDOWS);
    assert_eq!(item.kind, BannerKind::ImageOutOfDate);
    assert_eq!(item.lines.last().map(String::as_str), Some(STEP_STOPPED));
    let mismatched = snapshot(agent("failed", &[]), &["w:mismatch"]);
    assert_eq!(
        headings(&mismatched, WINDOWS),
        [(
            BannerKind::ImageDoesNotMatch,
            Tone::Error,
            "The runner image does not match Marshal".to_string()
        )]
    );
    let vms = [(GOLDEN_VM, "ready"), (GOLDEN_MACOS_VM, "failed")];
    let on_the_mac = snapshot(agent("failed", &vms), &["l:old", "m:old"]);
    assert_eq!(
        headings(&on_the_mac, MACOS)
            .into_iter()
            .map(|(_, _, heading)| heading)
            .collect::<Vec<_>>(),
        [
            "The golden VM is out of date",
            "The golden macOS VM is out of date"
        ]
    );
    // a ready image is not made one by a failure
    let ready = snapshot(agent("failed", &[]), &["w:ok"]);
    assert!(image_items(&view_of(&ready, WINDOWS)).is_empty());
}

#[test]
fn the_step_follows_what_the_runners_do_and_a_lost_contact_or_a_quit_keeps_the_last_state_heard() {
    let mut agents = Vec::new();
    for (state, step) in [
        ("running", STEP_OUT_OF_DATE),
        ("resuming", STEP_OUT_OF_DATE),
        ("stopping", STEP_OUT_OF_DATE),
        ("quitting", STEP_OUT_OF_DATE),
        ("hibernating", STEP_OUT_OF_DATE),
        ("stopped", STEP_STOPPED),
    ] {
        let mut agent = agent("", &[]);
        agent["state"] = state.into();
        if state == "stopped" {
            agent["reason"] = json!({"code": "no_pool_started", "message": "no pool started"});
        }
        agents.push((state, agent, step));
    }
    for (state, agent, step) in agents {
        let images = vec![warned(
            image("w:old"),
            json!([{"code": "image_old", "days": 12}]),
        )];
        let snapshot = with_images(agent, images);
        let connected = view_of(&snapshot, WINDOWS);
        assert_eq!(
            image_items(&connected)[0].lines.last().map(String::as_str),
            Some(step),
            "{state}"
        );
        let lost = Connection::LostContact {
            last_heard_ms: at(3, 50, 0),
            cause: Cause::Dropped,
        };
        for connection in [lost, Connection::Quitting] {
            let named = format!("{state}, {connection:?}");
            let view = build(&Input::new(connection, Some(&snapshot), now()));
            let items = image_items(&view);
            assert_eq!(items.len(), 1, "{named}");
            assert_eq!(
                items[0].lines.last().map(String::as_str),
                Some(step),
                "{named}"
            );
        }
    }
}

#[test]
fn every_image_has_one_item_at_most_in_every_state_of_the_agent() {
    // each with how many of its images call for an item
    let cases: [(Tokens, HostWords, usize); 6] = [
        (&["w:mismatch+old"], WINDOWS, 1),
        (&["w:old"], WINDOWS, 1),
        (&["l:mismatch", "m:mismatch"], MACOS, 2),
        (&["l:old", "m:old"], MACOS, 2),
        (&["l:ok", "m:ok"], MACOS, 0),
        (&["l:unused", "m:old"], MACOS, 1),
    ];
    for (tokens, words, expected) in cases {
        for agent in [
            agent("", &[]),
            stopped(),
            agent("failed", &[]),
            agent("failed/running", &[]),
        ] {
            let view = view_of(&snapshot(agent, tokens), words);
            let items = image_items(&view);
            assert_eq!(items.len(), expected, "{tokens:?}: {items:?}");
            let mut keys: Vec<_> = items
                .iter()
                .map(|item| item.announce_key.clone().expect("a key"))
                .collect();
            keys.sort();
            keys.dedup();
            assert_eq!(
                keys.len(),
                items.len(),
                "{tokens:?}: one item for each image"
            );
            // the region is the one list every tab shows, and each item is in it once
            assert!(
                view.banners()
                    .iter()
                    .filter(|banner| is_image_item(banner.kind))
                    .count()
                    == items.len()
            );
        }
    }
}

#[test]
fn the_region_holds_nothing_but_the_items_of_the_images_when_nothing_else_is_wrong() {
    let view = view_of(&snapshot(agent("", &[]), &["l:mismatch", "m:old"]), MACOS);
    let kinds: Vec<_> = list(&view)
        .region
        .items
        .iter()
        .map(|item| item.kind)
        .collect();
    assert_eq!(
        kinds,
        [BannerKind::ImageDoesNotMatch, BannerKind::ImageOutOfDate]
    );
}

/// the first line of every item an image gives, said by the live region.
#[test]
fn an_item_is_announced_as_its_heading_and_first_line() {
    let item = the_item(&snapshot(agent("", &[]), &["w:old"]), WINDOWS);
    assert_eq!(
        item.announcement,
        "The runner image is out of date. The image is 12 days old and should be rebuilt."
    );
    let item = the_item(&snapshot(agent("", &[]), &["w:mismatch"]), WINDOWS);
    assert_eq!(
        item.announcement,
        "The runner image does not match Marshal. It has image contract 2, and Marshal needs image contract 3."
    );
}

fn heard(announcer: &mut Announcer, view: &View, seconds: u64) -> Vec<String> {
    announcer
        .update(view, at(3, 52, 0) + seconds * 1_000)
        .messages
}

/// `w:old` with the age the warning gives.
fn old_for(days: u64) -> Snapshot {
    let image = warned(
        windows_image("3", "2 days ago", None),
        json!([{"code": "image_old", "days": days}]),
    );
    with_images(agent("", &[]), vec![image])
}

#[test]
fn an_item_is_said_once_and_not_again_when_the_days_in_its_first_line_grow() {
    let mut announcer = Announcer::new();
    let first = build(&Input::new(
        Connection::Connected,
        Some(&old_for(12)),
        now(),
    ));
    // what shows when the window opens is read with the page
    assert!(heard(&mut announcer, &first, 0).is_empty());
    let later = build(&Input::new(
        Connection::Connected,
        Some(&old_for(13)),
        now(),
    ));
    assert_ne!(
        image_items(&first)[0].announcement,
        image_items(&later)[0].announcement
    );
    assert!(heard(&mut announcer, &later, 30).is_empty());
    assert!(heard(&mut announcer, &later, 60).is_empty());
}

#[test]
fn an_item_is_said_when_it_appears_and_again_when_its_kind_changes() {
    let calm = build(&Input::new(
        Connection::Connected,
        Some(&calm_running()),
        now(),
    ));
    let may_be = patched("running", |_| {});
    let out_of_date = old_for(12);
    let mut announcer = Announcer::new();
    heard(&mut announcer, &calm, 0);
    let may_be = view_of(&may_be, WINDOWS);
    assert_eq!(
        heard(&mut announcer, &may_be, 10),
        [
            "The runner image may be out of date. Runner 2.338.2 was released 9 days ago, and a newer runner may exist."
        ]
    );
    assert!(heard(&mut announcer, &may_be, 20).is_empty());
    // the image goes from may be out of date to out of date: the new heading is said
    let mut aged = out_of_date;
    aged.images[0].warnings.push(
        serde_json::from_value(
            json!({"code": "runner_may_be_newer", "days": 9, "version": "2.338.2"}),
        )
        .unwrap(),
    );
    let aged = view_of(&aged, WINDOWS);
    assert_eq!(
        heard(&mut announcer, &aged, 30),
        ["The runner image is out of date. The image is 12 days old and should be rebuilt."]
    );
    assert!(heard(&mut announcer, &aged, 60).is_empty());
}

#[test]
fn a_golden_vms_item_appearing_beside_the_others_is_the_only_one_said() {
    let one = snapshot(agent("", &[]), &["l:old", "m:ok"]);
    let both = snapshot(agent("", &[]), &["l:old", "m:old"]);
    let mut announcer = Announcer::new();
    heard(&mut announcer, &view_of(&one, MACOS), 0);
    assert_eq!(
        heard(&mut announcer, &view_of(&both, MACOS), 10),
        [
            "The golden macOS VM is out of date. The golden macOS VM is 8 days old and should be rebuilt."
        ]
    );
}

#[test]
fn the_items_of_the_images_do_not_stand_for_the_summary_that_changes_with_them() {
    use marshal_view::GithubFeed;
    let waiting = |snapshot: &Snapshot| {
        build(
            &Input::new(Connection::Connected, Some(snapshot), now()).github(GithubFeed::Live {
                opened_ms: at(3, 50, 0),
                status: None,
            }),
        )
    };
    let status: marshal_cli::github_status::GithubStatus = serde_json::from_value({
        let mut value = crate::support::load_json("github/running");
        value["omitted_runners"] = 3.into();
        value
    })
    .unwrap();
    let may_be = load("running");
    let out_of_date = snapshot(agent("", &[]), &["w:old"]);
    let mismatch = snapshot(agent("", &[]), &["w:mismatch"]);
    for (name, snapshot) in [
        ("may be out of date", &may_be),
        ("out of date", &out_of_date),
        ("does not match", &mismatch),
    ] {
        let calm = patched("running", |value| {
            value["images"] = json!([]);
        });
        let before = waiting(&calm);
        let after = build(
            &Input::new(Connection::Connected, Some(snapshot), now()).github(GithubFeed::Live {
                opened_ms: at(3, 50, 0),
                status: Some(&status),
            }),
        );
        assert_ne!(before.summary.spoken, after.summary.spoken);
        let mut announcer = Announcer::new();
        heard(&mut announcer, &before, 0);
        let said = heard(&mut announcer, &after, 10);
        // the item first, then the note, then the summary, which no item stood for
        assert_eq!(said.len(), 3, "{name}: {said:?}");
        assert_eq!(said.last(), Some(&after.summary.spoken));
    }
}

#[test]
fn two_images_items_of_a_kind_have_links_that_differ_in_their_key_alone() {
    let snapshot = patched("running", |value| {
        value["images"] = json!([image("l:old"), image("m:old")]);
    });
    let view = view_of(&snapshot, MACOS);
    let items = image_items(&view);
    assert_eq!(items.len(), 2, "{items:?}");
    assert_eq!(items[0].kind, items[1].kind);
    assert_eq!(items[0].link, items[1].link, "one destination, the card");
    assert!(items[0].key.is_some());
    assert_ne!(items[0].key, items[1].key);
}

#[test]
fn the_link_adds_nothing_to_what_an_item_says() {
    let view = view_of(&load("packages_old"), WINDOWS);
    let items = image_items(&view);
    assert!(!items.is_empty(), "the fixture gives an image item");
    for item in items {
        assert!(!item.announcement.contains("Show the image"), "{item:?}");
        assert!(
            item.lines
                .iter()
                .all(|line| !line.contains("Show the image"))
        );
    }
}

#[test]
fn the_footer_has_only_the_request_budget_the_configuration_and_the_close_note() {
    for name in ["running", "image_out_of_date", "packages_old"] {
        let view = view_of(&load(name), WINDOWS);
        let footer = serde_json::to_value(&view.window.footer).unwrap();
        let mut keys: Vec<_> = footer.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(keys, ["configuration", "github", "note"]);
    }
}

#[test]
fn every_runner_backing_off_keeps_the_images_two_lines_only_where_it_has_no_item() {
    let missing = patched("every_runner_backing_off_image", |value| {
        value["images"][0]["lines"][1]["value"] = "missing".into();
    });
    let view = view_of(&missing, WINDOWS);
    assert!(image_items(&view).is_empty());
    let banner = list(&view).region.state.clone().expect("a state message");
    assert_eq!(banner.kind, BannerKind::EveryRunnerBacksOff);
    assert_eq!(
        banner.lines,
        [
            "Runner image: missing.",
            "The image was replaced outside Marshal. Stop the runners, then choose Build Image."
        ]
    );
    let mismatched = view_of(&load("every_runner_backing_off_image"), WINDOWS);
    assert_eq!(image_items(&mismatched).len(), 1);
    assert_eq!(
        list(&mismatched).region.state.as_ref().unwrap().lines,
        ["Each runner's reason is on its row below."]
    );
}

/// the stopped build's line for a build the user stopped, on a Mac listing both golden VMs.
fn mac_stopped(vms: &[(&str, &str)]) -> String {
    let snapshot = patched("running", |value| {
        value["agent"] = cancelled(vms);
        value["images"] = json!([image("l:ok"), image("m:ok")]);
    });
    let item = stopped_build(&view_of(&snapshot, MACOS)).expect("an item for the stopped build");
    assert_eq!(item.lines.len(), 1);
    item.lines[0].clone()
}

#[test]
fn a_stopped_build_names_the_image_on_windows_or_the_runner_image_when_none_is_known() {
    let named = view_of(&load("build_cancelled"), WINDOWS);
    let item = stopped_build(&named).expect("an item");
    assert_eq!(
        (item.kind, item.tone, item.heading.as_str()),
        (
            BannerKind::BuildStopped,
            Tone::Warning,
            "The build was stopped"
        )
    );
    assert_eq!(item.tone_word, "Warning: ");
    assert_eq!(
        item.lines,
        ["Check the image actions-runner:local: a stopped build may already have replaced it."]
    );
    assert_eq!(
        item.announcement,
        "The build was stopped. Check the image actions-runner:local: a stopped build may already have replaced it."
    );
    assert_plain(&item);
    let unnamed = patched("build_cancelled", |value| {
        value["images"][0]["name"] = "".into();
    });
    assert_eq!(
        stopped_build(&view_of(&unnamed, WINDOWS)).unwrap().lines,
        ["Check the runner image: a stopped build may already have replaced it."]
    );
}

#[test]
fn a_stopped_build_names_the_golden_vms_it_may_have_replaced_on_the_mac() {
    let it = |what: &str| format!("Check {what}: a stopped build may already have replaced it.");
    let them = "Check the golden VMs: a stopped build may already have replaced them.";
    // the VM the stop came during
    assert_eq!(
        mac_stopped(&[(GOLDEN_VM, "cancelled"), (GOLDEN_MACOS_VM, "not_started")]),
        it("the golden VM actions-runner:local")
    );
    assert_eq!(
        mac_stopped(&[(GOLDEN_VM, "ready"), (GOLDEN_MACOS_VM, "cancelled")]),
        it("the golden macOS VM")
    );
    // none said to be stopped: all the build covers
    assert_eq!(
        mac_stopped(&[(GOLDEN_VM, "not_started"), (GOLDEN_MACOS_VM, "not_started")]),
        them
    );
    // a build of the golden macOS VM alone
    assert_eq!(
        mac_stopped(&[(GOLDEN_MACOS_VM, "cancelled")]),
        it("the golden macOS VM")
    );
    assert_eq!(
        mac_stopped(&[(GOLDEN_MACOS_VM, "not_started")]),
        it("the golden macOS VM")
    );
}

#[test]
fn a_stopped_build_of_an_agent_that_does_not_name_the_golden_vms_names_the_golden_vm() {
    let snapshot = patched("running", |value| {
        value["agent"] = cancelled(&[]);
        value["images"] = json!([image("l:ok"), image("m:ok")]);
    });
    assert_eq!(
        stopped_build(&view_of(&snapshot, MACOS)).unwrap().lines,
        ["Check the golden VM actions-runner:local: a stopped build may already have replaced it."]
    );
    let unnamed = patched("running", |value| {
        value["agent"] = cancelled(&[]);
        value["images"] = json!([]);
    });
    assert_eq!(
        stopped_build(&view_of(&unnamed, MACOS)).unwrap().lines,
        ["Check the golden VM: a stopped build may already have replaced it."]
    );
}

#[test]
fn a_stopped_build_has_an_item_only_just_after_the_stop() {
    let snapshot = |agent: Value| with_images(agent, vec![image("w:ok")]);
    assert!(stopped_build(&view_of(&snapshot(cancelled(&[])), WINDOWS)).is_some());
    // a build that finished, failed, or ended long before the stop
    for outcome in ["ready", "failed"] {
        let mut ended = agent(outcome, &[]);
        ended["build"]["finished"] = ended["since"].clone();
        assert!(stopped_build(&view_of(&snapshot(ended), WINDOWS)).is_none());
    }
    let mut long_before = cancelled(&[]);
    long_before["build"]["finished"] = json!(at(3, 20, 0));
    assert!(stopped_build(&view_of(&snapshot(long_before), WINDOWS)).is_none());
    // the runners run again, or the stop was not the user's
    let mut running = cancelled(&[]);
    running["state"] = "running".into();
    assert!(stopped_build(&view_of(&snapshot(running), WINDOWS)).is_none());
    let mut other = cancelled(&[]);
    other["reason"] = json!({"code": "no_pool_started", "message": "no pool started"});
    assert!(stopped_build(&view_of(&snapshot(other), WINDOWS)).is_none());
}

#[test]
fn the_stopped_build_is_said_once() {
    let before = with_images(stopped(), vec![image("w:ok")]);
    let after = with_images(cancelled(&[]), vec![image("w:ok")]);
    let mut announcer = Announcer::new();
    heard(&mut announcer, &view_of(&before, WINDOWS), 0);
    let said = heard(&mut announcer, &view_of(&after, WINDOWS), 10);
    assert!(
        said.contains(
            &"The build was stopped. Check the image actions-runner:local: a stopped build may already have replaced it."
                .to_string()
        ),
        "{said:?}"
    );
    assert!(heard(&mut announcer, &view_of(&after, WINDOWS), 40).is_empty());
}

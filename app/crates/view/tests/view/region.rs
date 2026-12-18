//! the region that leads every tab: the state message, then the host's problems in tone
//! and kind order, each with its words, nothing drawn when it holds nothing, none in
//! the full window, and each message announced once.

use marshal_cli::agent::snapshot::Snapshot;
use marshal_cli::github_status::GithubStatus;
use marshal_view::{
    Announcer, BannerKind, Connection, Destination, FailedUpdate, GithubFeed, Input, Tab, Tone,
    UpdateFailureReason, UpdateOutcome, UpdateState, View, build,
};
use serde_json::{Value, json};

use crate::support::{at, calm_running, list, load, load_json, now, patched};

const LOG: &str = r"%LOCALAPPDATA%\marshal\logs\";

/// the fixture of a running window whose every runner backs off, with the problems of the
/// host as a whole in it: a container left, no token, a list cut short, a listener whose token
/// store failed, and the last valid configuration kept while a migration of `config.json`
/// waits.
fn with_host_problems(change: impl FnOnce(&mut Value)) -> Snapshot {
    patched("every_runner_backing_off", |value| {
        value["leftovers"] = json!([
            { "kind": "container", "name": "site-1-20261104033907412" }
        ]);
        value["omitted"] = json!({ "runners": 2 });
        value["configuration"]["status"] = "invalid".into();
        value["configuration"]["problems"] = json!(["line 9: pool[0].runners: must be an integer"]);
        value["configuration"]["in_use"] =
            json!({ "source": "last_valid", "read_at": at(1, 5, 0) });
        value["configuration"]["migration"] = json!({ "state": "pending" });
        value["pools"][0]["on_demand"] = json!({
            "name": "app-set", "state": "store_error",
            "store_error_kind": "needs_user", "store_error_code": 1312
        });
        set_no_token(value);
        change(value);
    })
}

/// two images beside the first, which may be out of date for its runner: one that is out of
/// date and one that does not match, as an extra image of a Windows host is.
fn with_two_more_images(value: &mut Value) {
    let images = value["images"].as_array_mut().expect("images");
    images.push(json!({
        "name": "extra-old",
        "lines": [{ "name": "image-contract", "value": "3" }],
        "warnings": [{ "code": "image_old", "days": 12 }]
    }));
    images.push(json!({
        "name": "extra-new",
        "lines": [{ "name": "image-contract", "value": "mismatch (image 2, CLI 3)" }],
        "warnings": []
    }));
}

fn set_no_token(value: &mut Value) {
    match value {
        Value::Object(map) => {
            if let Some(token) = map.get_mut("has_token") {
                *token = false.into();
            }
            map.values_mut().for_each(set_no_token);
        }
        Value::Array(items) => items.iter_mut().for_each(set_no_token),
        _ => {}
    }
}

fn status_with(change: impl FnOnce(&mut Value)) -> GithubStatus {
    let mut value = load_json("github/running");
    change(&mut value);
    serde_json::from_value(value).expect("a github value")
}

fn paused() -> GithubStatus {
    status_with(|value| {
        value["budget"]["remaining"] = 410.into();
        value["budget"]["level"] = "paused".into();
    })
}

/// a paused budget and an oversize value that left three runners out.
fn paused_and_oversize() -> GithubStatus {
    status_with(|value| {
        value["budget"]["remaining"] = 410.into();
        value["budget"]["level"] = "paused".into();
        value["omitted_runners"] = 3.into();
    })
}

/// a feed with no entry for this computer, after an update that did not install: both update
/// items show.
fn update_trouble() -> UpdateState {
    UpdateState {
        latest: UpdateOutcome::NoEntry,
        failed: Some(FailedUpdate {
            version: "0.4.1".into(),
            reason: UpdateFailureReason::SignatureNotVerified,
        }),
        checked_ms: Some(at(3, 15, 0)),
        next_check_ms: Some(at(4, 15, 0)),
        cannot_drain: None,
    }
}

fn input<'a>(snapshot: &'a Snapshot, status: Option<&'a GithubStatus>) -> Input<'a> {
    let input = Input::new(Connection::Connected, Some(snapshot), now());
    match status {
        Some(status) => input.github(GithubFeed::Live {
            opened_ms: at(3, 50, 0),
            status: Some(status),
        }),
        None => input,
    }
}

#[test]
fn the_region_holds_the_state_message_then_every_item_in_tone_and_kind_order() {
    let snapshot = with_host_problems(with_two_more_images);
    let status = paused_and_oversize();
    let updates = update_trouble();
    let view = build(
        &input(&snapshot, Some(&status))
            .after_moved(true)
            .updates(&updates),
    );
    let region = &list(&view).region;
    assert_eq!(region.heading, "Messages");
    assert_eq!(
        region.state.as_ref().map(|banner| banner.kind),
        Some(BannerKind::EveryRunnerBacksOff)
    );
    let items: Vec<_> = region
        .items
        .iter()
        .map(|banner| (banner.kind, banner.tone))
        .collect();
    assert_eq!(
        items,
        [
            (BannerKind::ImageDoesNotMatch, Tone::Error),
            (BannerKind::ContainerLeft, Tone::Warning),
            (BannerKind::NoTokens, Tone::Warning),
            (BannerKind::Truncated, Tone::Warning),
            (BannerKind::GithubPaused, Tone::Warning),
            (BannerKind::NotListening, Tone::Warning),
            (BannerKind::ImageMayBeOutOfDate, Tone::Warning),
            (BannerKind::ImageOutOfDate, Tone::Warning),
            (BannerKind::ConfigurationLastValid, Tone::Warning),
            (BannerKind::ConfigurationPending, Tone::Warning),
            (BannerKind::UpdateFailed, Tone::Warning),
            (BannerKind::FeedMissing, Tone::Warning),
            (BannerKind::AfterMoved, Tone::Neutral),
            (BannerKind::GithubOversize, Tone::Neutral),
        ]
    );
    let kinds: Vec<_> = view.banners().iter().map(|banner| banner.kind).collect();
    assert_eq!(kinds[0], BannerKind::EveryRunnerBacksOff);
    assert_eq!(kinds.len(), 15);
}

#[test]
fn the_stopped_builds_item_comes_after_the_images_and_before_the_configuration() {
    // a build the user stopped ends the runners, so no leftover item stands beside it: the
    // state message folds the leftovers in
    let snapshot = with_host_problems(|value| {
        with_two_more_images(value);
        value["agent"]["state"] = "stopped".into();
        value["agent"]["reason"] = json!({ "code": "by_you", "message": "stopped by you" });
        value["agent"]["build"] = json!({
            "started": at(3, 40, 0),
            "outcome": "cancelled",
            "finished": value["agent"]["since"].clone(),
        });
    });
    let view = build(&input(&snapshot, None).after_moved(true));
    let region = &list(&view).region;
    assert_eq!(
        region.state.as_ref().map(|banner| banner.kind),
        Some(BannerKind::StoppedByYou)
    );
    let kinds: Vec<_> = region.items.iter().map(|banner| banner.kind).collect();
    assert_eq!(
        kinds,
        [
            BannerKind::ImageDoesNotMatch,
            BannerKind::NoTokens,
            BannerKind::Truncated,
            BannerKind::NotListening,
            BannerKind::ImageMayBeOutOfDate,
            BannerKind::ImageOutOfDate,
            BannerKind::BuildStopped,
            BannerKind::ConfigurationLastValid,
            BannerKind::ConfigurationPending,
            BannerKind::AfterMoved,
        ]
    );
}

#[test]
fn the_count_follows_the_state_message_and_every_item_by_tone() {
    let snapshot = with_host_problems(with_two_more_images);
    let status = paused_and_oversize();
    let updates = update_trouble();
    let view = build(
        &input(&snapshot, Some(&status))
            .after_moved(true)
            .updates(&updates),
    );
    assert_eq!(
        list(&view).region.count.as_deref(),
        Some("2 errors · 11 warnings · 2 notes")
    );
    let two_tones = build(&input(&snapshot, None));
    let region = &list(&two_tones).region;
    assert_eq!(region.items.len(), 9);
    assert_eq!(region.count.as_deref(), Some("2 errors · 8 warnings"));
}

#[test]
fn every_message_carries_the_word_of_its_tone_that_starts_its_heading() {
    let snapshot = with_host_problems(with_two_more_images);
    let status = paused_and_oversize();
    let updates = update_trouble();
    let view = build(
        &input(&snapshot, Some(&status))
            .after_moved(true)
            .updates(&updates),
    );
    let words: Vec<_> = view
        .banners()
        .iter()
        .map(|banner| (banner.tone, banner.tone_word))
        .collect();
    assert_eq!(words.len(), 15);
    for (tone, word) in words {
        assert_eq!(
            word,
            match tone {
                Tone::Error => "Error: ",
                Tone::Warning => "Warning: ",
                Tone::Neutral => "Note: ",
            }
        );
    }
}

#[test]
fn each_item_keeps_its_heading_lines_link_and_announcement() {
    let snapshot = with_host_problems(|_| {});
    let status = paused_and_oversize();
    let updates = update_trouble();
    let view = build(
        &input(&snapshot, Some(&status))
            .after_moved(true)
            .updates(&updates),
    );
    let items = &list(&view).region.items;
    let words: Vec<_> = items
        .iter()
        .map(|banner| (banner.heading.as_str(), banner.announcement.as_str()))
        .collect();
    assert_eq!(
        words,
        [
            (
                "A container could not be removed",
                "A container could not be removed"
            ),
            (
                "No repository has a token yet",
                "No repository has a token yet. Set a token for each repository, then choose Start All."
            ),
            (
                "Part of the list is left out",
                "Part of the list is left out. The agent's list was too large to send whole. Not shown: 2 runners."
            ),
            (
                "GitHub checks paused until 04:05",
                "GitHub checks paused until 04:05: 410 of 5,000 requests left this hour. Runner states on this computer still update."
            ),
            // a listener's card says its item, so the item says nothing
            ("app is not listening", ""),
            (
                "The runner image may be out of date",
                "The runner image may be out of date. Runner 2.338.2 was released 9 days ago, and a newer runner may exist."
            ),
            (
                "Marshal runs the configuration it read today 01:05",
                "Marshal runs the configuration it read today 01:05. config.toml is not valid (line 9: pool[0].runners: must be an integer). Fix the file, then quit Marshal and launch it again."
            ),
            (
                "Marshal migrates config.json when it next starts",
                "Marshal migrates config.json when it next starts. Quit Marshal and launch it again."
            ),
            (
                "The update to 0.4.1 did not install",
                "The update to 0.4.1 did not install. Its download's signature did not verify."
            ),
            (
                "The update feed has no entry for this computer",
                "The update feed has no entry for this computer. Marshal cannot update itself."
            ),
            (
                "The last agent ended because Marshal was moved",
                "The last agent ended because Marshal was moved"
            ),
            (
                "GitHub's state cannot be shown for 3 runners: the agent's report is too large",
                "GitHub's state cannot be shown for 3 runners: the agent's report is too large"
            ),
        ]
    );
    assert_eq!(
        items[0].lines,
        [format!(
            "site-1-20261104033907412 remains; the next start removes it. The log in {LOG} says why."
        )]
    );
    assert_eq!(
        items[0].link.as_ref().map(|link| link.label.as_str()),
        Some("Open Log Folder")
    );
    // the update items link to the Updates row, the listener's to its token on Tokens, the image
    // items and the stopped build's to the image card, and no other item has a link
    let jumps = |tab, target: &str| Destination::Jump {
        tab,
        target: target.to_string(),
    };
    for banner in items.iter().skip(1) {
        let link = banner.link.as_ref();
        let expected = match banner.kind {
            BannerKind::UpdateFailed | BannerKind::FeedMissing => {
                Some(("Show Updates", jumps(Tab::Settings, "marshal:updates")))
            }
            BannerKind::NotListening => Some((
                "Show the token",
                jumps(Tab::Tokens, "row:owner/app:primary"),
            )),
            BannerKind::ImageDoesNotMatch
            | BannerKind::ImageOutOfDate
            | BannerKind::ImageMayBeOutOfDate
            | BannerKind::BuildStopped => Some(("Show the image", jumps(Tab::Pools, "image-card"))),
            _ => None,
        };
        assert_eq!(
            link.map(|link| (link.label.as_str(), link.opens.clone())),
            expected,
            "{:?}",
            banner.kind
        );
    }
    assert!(items.iter().all(|banner| banner.action.is_none()));
    assert_eq!(
        items[4].lines,
        ["The token store failed: needs_user · code 1312. Replace its token on Tokens."]
    );
    assert_eq!(
        items[5].lines,
        ["Runner 2.338.2 was released 9 days ago, and a newer runner may exist."]
    );
    assert_eq!(
        items[6].lines,
        [
            "config.toml is not valid (line 9: pool[0].runners: must be an integer). Fix the file, then quit Marshal and launch it again."
        ]
    );
    assert_eq!(items[7].lines, ["Quit Marshal and launch it again."]);
    assert_eq!(items[8].lines, ["Its download's signature did not verify."]);
    assert_eq!(
        items[9].lines,
        [
            "Marshal cannot update itself.",
            "This is a publishing error: report it at github.com/axross/runners/issues."
        ]
    );
    assert_eq!(
        items[10].lines,
        [
            "Marshal was moved, renamed or replaced while it ran, so its agent stopped every runner and ended. This copy started a new agent."
        ]
    );
    assert!(items[11].lines.is_empty());
}

#[test]
fn a_region_with_nothing_in_it_holds_no_message() {
    let view = build(&Input::new(
        Connection::Connected,
        Some(&calm_running()),
        now(),
    ));
    let region = &list(&view).region;
    assert!(region.state.is_none());
    assert!(region.items.is_empty());
    assert_eq!(region.count, None);
    assert!(view.banners().is_empty());
}

#[test]
fn the_full_window_has_no_region() {
    let view = build(&Input::new(Connection::NotAnswering, None, now()));
    assert!(view.list().is_none());
    assert!(view.banners().is_empty());
}

fn heard(announcer: &mut Announcer, view: &View, seconds: u64) -> Vec<String> {
    announcer
        .update(view, at(3, 52, 0) + seconds * 1_000)
        .messages
}

#[test]
fn the_first_view_with_every_message_is_the_baseline() {
    let snapshot = with_host_problems(|_| {});
    let status = paused_and_oversize();
    let view = build(&input(&snapshot, Some(&status)).after_moved(true));
    let mut announcer = Announcer::new();
    assert!(heard(&mut announcer, &view, 0).is_empty());
    assert!(heard(&mut announcer, &view, 30).is_empty());
}

#[test]
fn an_item_is_announced_once_when_it_appears_and_not_again_while_it_shows() {
    let quiet = with_host_problems(|value| {
        value["leftovers"] = json!([]);
        value["omitted"] = json!({});
    });
    let cut = with_host_problems(|value| value["leftovers"] = json!([]));
    let mut announcer = Announcer::new();
    heard(&mut announcer, &build(&input(&quiet, None)), 0);

    let appears = heard(&mut announcer, &build(&input(&cut, None)), 1);
    assert_eq!(
        appears,
        [
            "Part of the list is left out. The agent's list was too large to send whole. Not shown: 2 runners."
        ]
    );
    assert!(heard(&mut announcer, &build(&input(&cut, None)), 30).is_empty());
}

#[test]
fn an_item_that_arrives_ahead_of_one_showing_does_not_announce_it_again() {
    let snapshot = with_host_problems(|_| {});
    let behind = build(&input(&snapshot, None).after_moved(true));
    let mut announcer = Announcer::new();
    heard(&mut announcer, &behind, 0);

    let status = paused();
    let ahead = build(&input(&snapshot, Some(&status)).after_moved(true));
    assert_eq!(
        heard(&mut announcer, &ahead, 1),
        [
            "GitHub checks paused until 04:05: 410 of 5,000 requests left this hour. Runner states on this computer still update."
        ]
    );
}

#[test]
fn a_note_about_github_status_does_not_stand_for_the_summary_that_changes_with_it() {
    let snapshot = load("running");
    let waiting = build(
        &Input::new(Connection::Connected, Some(&snapshot), now()).github(GithubFeed::Live {
            opened_ms: at(3, 50, 0),
            status: None,
        }),
    );
    let status = status_with(|value| value["omitted_runners"] = 3.into());
    let arrived = build(&input(&snapshot, Some(&status)));
    assert_ne!(waiting.summary.spoken, arrived.summary.spoken);
    assert!(arrived.summary.spoken.ends_with("2 running jobs"));
    let mut announcer = Announcer::new();
    heard(&mut announcer, &waiting, 0);
    // the note first, then the summary
    assert_eq!(
        heard(&mut announcer, &arrived, 10),
        [
            "GitHub's state cannot be shown for 3 runners: the agent's report is too large"
                .to_string(),
            arrived.summary.spoken.clone(),
        ]
    );
    assert!(heard(&mut announcer, &arrived, 40).is_empty());
}

#[test]
fn a_message_of_another_kind_still_stands_for_the_summary_that_changes_with_it() {
    let snapshot = load("running");
    let waiting = build(
        &Input::new(Connection::Connected, Some(&snapshot), now()).github(GithubFeed::Live {
            opened_ms: at(3, 50, 0),
            status: None,
        }),
    );
    let status = paused();
    let arrived = build(&input(&snapshot, Some(&status)));
    assert_ne!(waiting.summary.spoken, arrived.summary.spoken);
    let mut announcer = Announcer::new();
    heard(&mut announcer, &waiting, 0);
    assert_eq!(
        heard(&mut announcer, &arrived, 10),
        [
            "GitHub checks paused until 04:05: 410 of 5,000 requests left this hour. Runner states on this computer still update."
        ]
    );
}

/// the view before GitHub's first value arrives.
fn awaiting_github(snapshot: &Snapshot) -> View {
    build(
        &Input::new(Connection::Connected, Some(snapshot), now()).github(GithubFeed::Live {
            opened_ms: at(3, 50, 0),
            status: None,
        }),
    )
}

#[test]
fn a_pool_notice_stands_for_the_summary_that_changes_with_it() {
    // the recorded running state skips one pool for want of a token, and says so
    let unexplained = patched("running", |value| {
        value["pools"][2]["state"] = "running".into();
        value["pools"][2]["reason"] = Value::Null;
        value["pools"][2]["has_token"] = true.into();
    });
    let skipped = load("running");
    let status = status_with(|_| {});
    let waiting = awaiting_github(&unexplained);
    assert_eq!(
        waiting
            .attention
            .iter()
            .map(|each| each.text.clone())
            .collect::<Vec<_>>(),
        Vec::<String>::new()
    );
    let arrived = build(&input(&skipped, Some(&status)));
    assert_ne!(waiting.summary.spoken, arrived.summary.spoken);
    assert_eq!(arrived.attention.len(), 1);
    let mut announcer = Announcer::new();
    heard(&mut announcer, &waiting, 0);
    assert_eq!(
        heard(&mut announcer, &arrived, 10),
        ["Pool docs: No token for owner/docs. Start All skipped this pool."]
    );
}

#[test]
fn a_note_about_github_status_beside_another_message_leaves_the_summary_unsaid() {
    let snapshot = load("running");
    let left = patched("running", |value| {
        value["leftovers"] = json!([
            { "kind": "container", "name": "site-1-20261104033907412" }
        ]);
    });
    let status = status_with(|value| value["omitted_runners"] = 3.into());
    let waiting = awaiting_github(&snapshot);
    let arrived = build(&input(&left, Some(&status)));
    assert_ne!(waiting.summary.spoken, arrived.summary.spoken);
    let mut announcer = Announcer::new();
    heard(&mut announcer, &waiting, 0);
    // the warning is listed before the note, which does not stand for the summary
    assert_eq!(
        heard(&mut announcer, &arrived, 10),
        [
            "A container could not be removed".to_string(),
            "GitHub's state cannot be shown for 3 runners: the agent's report is too large"
                .to_string(),
        ]
    );
}

#[test]
fn each_unavailable_note_is_said_before_the_summary_that_changes_with_it() {
    let snapshot = load("running");
    let status = status_with(|_| {});
    let live = build(&input(&snapshot, Some(&status)));
    for (feed, said) in [
        (
            GithubFeed::Unavailable,
            "GitHub status unavailable: the running agent does not report it.",
        ),
        (
            GithubFeed::UnavailableForNow,
            "GitHub status unavailable for now: the agent has no room for another subscription. Asking again every 60 s.",
        ),
    ] {
        let unavailable =
            build(&Input::new(Connection::Connected, Some(&snapshot), now()).github(feed));
        assert_ne!(live.summary.spoken, unavailable.summary.spoken);
        let mut announcer = Announcer::new();
        heard(&mut announcer, &live, 0);
        assert_eq!(
            heard(&mut announcer, &unavailable, 10),
            [said.to_string(), unavailable.summary.spoken.clone()]
        );
    }
}

#[test]
fn the_region_holds_the_item_for_config_json_run_in_the_same_order() {
    let snapshot = with_host_problems(|value| {
        value["configuration"]["status"] = "missing".into();
        value["configuration"]["problems"] = json!([]);
        value["configuration"]["in_use"] = json!({ "source": "json", "read_at": at(3, 15, 0) });
        value["configuration"]["migration"] = json!({
            "state": "failed",
            "reason": "config.toml was not written: denied"
        });
    });
    let status = paused_and_oversize();
    let view = build(&input(&snapshot, Some(&status)).after_moved(true));
    let items: Vec<_> = list(&view)
        .region
        .items
        .iter()
        .map(|banner| (banner.kind, banner.tone))
        .collect();
    assert_eq!(
        items,
        [
            (BannerKind::ContainerLeft, Tone::Warning),
            (BannerKind::NoTokens, Tone::Warning),
            (BannerKind::Truncated, Tone::Warning),
            (BannerKind::GithubPaused, Tone::Warning),
            (BannerKind::NotListening, Tone::Warning),
            (BannerKind::ImageMayBeOutOfDate, Tone::Warning),
            (BannerKind::ConfigurationJson, Tone::Warning),
            (BannerKind::AfterMoved, Tone::Neutral),
            (BannerKind::GithubOversize, Tone::Neutral),
        ]
    );
}

#[test]
fn the_unavailable_items_come_after_the_configuration_in_the_neutral_tone() {
    let snapshot = with_host_problems(|_| {});
    for (feed, kind) in [
        (GithubFeed::Unavailable, BannerKind::GithubUnavailable),
        (
            GithubFeed::UnavailableForNow,
            BannerKind::GithubUnavailableForNow,
        ),
    ] {
        let view = build(
            &Input::new(Connection::Connected, Some(&snapshot), now())
                .github(feed)
                .after_moved(true),
        );
        let items: Vec<_> = list(&view)
            .region
            .items
            .iter()
            .map(|banner| (banner.kind, banner.tone))
            .collect();
        assert_eq!(
            items,
            [
                (BannerKind::ContainerLeft, Tone::Warning),
                (BannerKind::NoTokens, Tone::Warning),
                (BannerKind::Truncated, Tone::Warning),
                (BannerKind::NotListening, Tone::Warning),
                (BannerKind::ImageMayBeOutOfDate, Tone::Warning),
                (BannerKind::ConfigurationLastValid, Tone::Warning),
                (BannerKind::ConfigurationPending, Tone::Warning),
                (BannerKind::AfterMoved, Tone::Neutral),
                (kind, Tone::Neutral),
            ]
        );
    }
}

#[test]
fn each_unavailable_item_is_announced_once_by_the_region_and_not_through_the_github_queue() {
    let snapshot = load("running");
    let quiet = build(&Input::new(Connection::Connected, Some(&snapshot), now()));
    for (feed, said) in [
        (
            GithubFeed::Unavailable,
            "GitHub status unavailable: the running agent does not report it.",
        ),
        (
            GithubFeed::UnavailableForNow,
            "GitHub status unavailable for now: the agent has no room for another subscription. Asking again every 60 s.",
        ),
    ] {
        let view = build(&Input::new(Connection::Connected, Some(&snapshot), now()).github(feed));
        assert!(view.github_attention.is_empty());
        let mut announcer = Announcer::new();
        heard(&mut announcer, &quiet, 0);
        assert_eq!(heard(&mut announcer, &view, 1), [said]);
        // nothing is said again while it shows, nor when the queue's 5 s spacing falls due
        for seconds in [2, 7, 30, 90] {
            assert!(heard(&mut announcer, &view, seconds).is_empty());
        }
    }
}

#[test]
fn the_oversize_item_is_announced_once_as_its_heading_whatever_its_count() {
    let snapshot = load("running");
    let with = |omitted: u32| status_with(|value| value["omitted_runners"] = omitted.into());
    let (none, one, two) = (with(0), with(1), with(2));
    let mut announcer = Announcer::new();
    heard(&mut announcer, &build(&input(&snapshot, Some(&none))), 0);
    assert_eq!(
        heard(&mut announcer, &build(&input(&snapshot, Some(&one))), 1),
        ["GitHub's state cannot be shown for 1 runner: the agent's report is too large"]
    );
    assert!(heard(&mut announcer, &build(&input(&snapshot, Some(&two))), 2).is_empty());
    assert!(heard(&mut announcer, &build(&input(&snapshot, Some(&two))), 60).is_empty());
}

#[test]
fn the_footer_holds_only_the_budget_line_in_every_state_of_the_feed() {
    let snapshot = load("running");
    let status = paused();
    for (feed, lines) in [
        (GithubFeed::Off, 0),
        (GithubFeed::Unavailable, 0),
        (GithubFeed::UnavailableForNow, 0),
        (
            GithubFeed::Live {
                opened_ms: at(3, 50, 0),
                status: None,
            },
            1,
        ),
        (
            GithubFeed::Live {
                opened_ms: at(3, 50, 0),
                status: Some(&status),
            },
            1,
        ),
    ] {
        let view = build(&Input::new(Connection::Connected, Some(&snapshot), now()).github(feed));
        assert_eq!(view.window.footer.github.len(), lines);
        assert!(
            view.window
                .footer
                .github
                .iter()
                .all(|line| line.starts_with("GitHub requests: "))
        );
    }
}

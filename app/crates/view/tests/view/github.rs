//! GitHub status in the view, from the recorded `running` snapshot and a recorded
//! `github` value: each runner's GitHub state in words, the checking-before-not-listed
//! rule, the job and its Open run, the pool notices, the budget, the pause, the summary's
//! running jobs, and the announcements, queued and said once each.

use marshal_cli::agent::snapshot::Snapshot;
use marshal_cli::github_status::GithubStatus;
use marshal_view::{
    BannerKind, Connection, GithubFeed, HIDDEN_NAMES, Input, Tracker, View, build, job_page,
};
use serde_json::Value;

use crate::support::{at, clock_at, list, load, load_json, now, patched};

/// when the window opened in these tests: before the recorded check at 03:51:40.
const OPENED: (u64, u64, u64) = (3, 50, 0);

fn github_of(change: impl FnOnce(&mut Value)) -> GithubStatus {
    let mut value = load_json("github/running");
    change(&mut value);
    serde_json::from_value(value).expect("a github value")
}

fn live(status: &GithubStatus) -> GithubFeed<'_> {
    GithubFeed::Live {
        opened_ms: at(OPENED.0, OPENED.1, OPENED.2),
        status: Some(status),
    }
}

fn view_with(status: &GithubStatus) -> View {
    let snapshot = load("running");
    build(&Input::new(Connection::Connected, Some(&snapshot), now()).github(live(status)))
}

fn mixed_snapshot() -> Snapshot {
    let mut snapshot = load("running");
    snapshot.pools[0].runners[0].workload = Some("shared".to_string());
    let pool = &mut snapshot.pools[1];
    pool.repository.clear();
    pool.organization = Some("EXAMPLE-ORG".to_string());
    pool.runner_group = Some("build".to_string());
    pool.runners_up = 3;
    for (runner, name) in pool.runners.iter_mut().zip(["shared", "offline", "idle"]) {
        runner.state = "running".to_string();
        runner.workload = Some(name.to_string());
        runner.reason = None;
        runner.since = at(3, 39, 0);
    }
    snapshot.runners_up = 5;
    snapshot
}

fn mixed_github(change: impl FnOnce(&mut Value)) -> GithubStatus {
    github_of(|value| {
        value["repositories"][0]["runners"][0]["name"] = "shared".into();
        value["repositories"][1]["runners"][0]["name"] = "shared".into();
        value["repositories"][1]["runners"][0]["github"] = "idle".into();
        value["repositories"][1]["job_names"] = "hidden".into();
        value["organizations"] = serde_json::json!([
            {
                "organization": "other-org", "runner_group": "build",
                "checked_at": at(3, 51, 40), "status": "not_found",
                "runners": [{"name": "shared", "github": "offline"}]
            },
            {
                "organization": "example-org", "runner_group": "other",
                "checked_at": at(3, 51, 40), "status": "token_rejected",
                "runners": [{"name": "shared", "github": "idle"}]
            },
            {
                "organization": "example-org", "runner_group": "Build",
                "checked_at": at(3, 51, 40), "status": "error",
                "runners": [{"name": "shared", "github": "offline"}]
            },
            {
                "organization": "example-org", "runner_group": "build",
                "checked_at": at(3, 51, 40), "status": "ok",
                "runners": [
                    {"name": "idle", "github": "idle"},
                    {"name": "SHARED", "github": "offline"},
                    {"name": "shared", "github": "busy"},
                    {"name": "offline", "github": "offline"},
                    {"name": "not-on-this-host", "github": "busy"},
                    {"name": "app-2-20261104031530871", "github": "busy"}
                ]
            }
        ]);
        change(value);
    })
}

/// each runner row's container and GitHub words, in list order.
fn states(view: &View) -> Vec<(Option<String>, Option<String>)> {
    list(view)
        .pools
        .iter()
        .flat_map(|card| &card.runners)
        .map(|row| (row.container.clone(), row.github.clone()))
        .collect()
}

fn pair(container: Option<&str>, github: Option<&str>) -> (Option<String>, Option<String>) {
    (container.map(str::to_string), github.map(str::to_string))
}

fn notes(view: &View, pool: usize) -> Vec<String> {
    list(view).pools[pool]
        .github_notes
        .iter()
        .map(|note| match &note.line {
            Some(line) => format!("{} | {line}", note.text),
            None => note.text.clone(),
        })
        .collect()
}

#[test]
fn each_registered_runner_shows_githubs_state_in_words_beside_its_local_state() {
    let status = github_of(|_| {});
    let view = view_with(&status);
    assert_eq!(
        states(&view),
        [
            pair(
                Some("app-1-20261104031522114"),
                Some("GitHub: running a job")
            ),
            pair(Some("app-2-20261104031530871"), Some("GitHub: idle")),
            pair(
                Some("site-1-20261104033907412"),
                Some("GitHub: running a job")
            ),
            // registering and backing off: no registration, so no GitHub state
            pair(None, None),
            pair(None, None),
        ]
    );
    let row = &list(&view).pools[0].runners[0];
    assert_eq!(
        row.state, "Container running",
        "the local state stays first"
    );
    assert_eq!(
        row.label,
        "app, Runner 1, container running, GitHub: running a job"
    );
    assert_eq!(row.job.as_deref(), Some("CI · test (ubuntu-latest)"));
    let open = row.open_run.as_ref().unwrap();
    assert_eq!(open.label, "Open run");
    assert_eq!(
        open.name,
        "Open run of CI · test (ubuntu-latest), app, Runner 1, on GitHub"
    );
    assert_eq!(open.runner, "app-1-20261104031522114");
    // a busy runner whose job is not known yet shows no name and no link
    let site = &list(&view).pools[1].runners[0];
    assert_eq!(site.job, None);
    assert_eq!(site.open_run, None);
}

#[test]
fn offline_not_listed_and_a_word_this_reader_does_not_know_which_reads_as_checking() {
    let status = github_of(|value| {
        let runners = &mut value["repositories"][0]["runners"];
        runners[0]["github"] = "offline".into();
        runners[0]["job"] = Value::Null;
        runners[1]["github"] = "draining".into();
        value["repositories"][1]["runners"] = Value::Array(Vec::new());
    });
    let view = view_with(&status);
    assert_eq!(
        states(&view)[..3],
        [
            pair(Some("app-1-20261104031522114"), Some("GitHub: offline")),
            pair(Some("app-2-20261104031530871"), Some("GitHub: checking…")),
            pair(Some("site-1-20261104033907412"), Some("GitHub: not listed")),
        ]
    );
}

#[test]
fn a_runner_that_entered_its_state_after_the_last_check_reads_as_checking_not_as_not_listed() {
    let status = github_of(|value| {
        value["repositories"][1]["runners"] = Value::Array(Vec::new());
    });
    // the site runner's state began at 03:52:00, after the check at 03:51:40
    let snapshot = {
        let mut value = load_json("running");
        value["pools"][1]["runners"][0]["since"] = at(3, 52, 0).into();
        serde_json::from_value(value).unwrap()
    };
    let view = build(
        &Input::new(Connection::Connected, Some(&snapshot), clock_at(3, 52, 5))
            .github(live(&status)),
    );
    assert_eq!(
        states(&view)[2],
        pair(Some("site-1-20261104033907412"), Some("GitHub: checking…"))
    );
}

#[test]
fn a_check_from_before_the_window_opened_reads_as_checking() {
    let status = github_of(|_| {});
    let snapshot = load("running");
    let view = build(
        &Input::new(Connection::Connected, Some(&snapshot), now()).github(GithubFeed::Live {
            opened_ms: at(3, 51, 50),
            status: Some(&status),
        }),
    );
    assert!(
        states(&view)
            .iter()
            .filter_map(|(_, github)| github.as_deref())
            .all(|github| github == "GitHub: checking…")
    );
    assert_eq!(
        view.window.footer.github[0],
        "GitHub requests: 4,210 of 5,000 left this hour · resets 04:05 · checked every 15\u{a0}s · as of 03:51"
    );
}

#[test]
fn a_window_opened_during_a_pause_or_while_github_cannot_answer_keeps_the_last_values() {
    let paused = github_of(|value| {
        value["budget"]["level"] = "paused".into();
    });
    let unreachable = github_of(|value| {
        value["repositories"][0]["status"] = "unreachable".into();
    });
    let snapshot = load("running");
    let reopened = |status| {
        build(
            &Input::new(Connection::Connected, Some(&snapshot), now()).github(GithubFeed::Live {
                opened_ms: at(3, 51, 50),
                status: Some(status),
            }),
        )
    };
    for status in [&paused, &unreachable] {
        let view = reopened(status);
        let row = &list(&view).pools[0].runners[0];
        assert_eq!(row.github.as_deref(), Some("GitHub: running a job"));
        assert_eq!(row.github_checked.as_deref(), Some("checked 03:51"));
        assert_eq!(row.job.as_deref(), Some("CI · test (ubuntu-latest)"));
    }
    assert!(reopened(&paused).summary.spoken.ends_with("2 running jobs"));
}

#[test]
fn runners_an_oversize_value_left_out_are_marked_not_shown_and_counted() {
    let status = github_of(|value| {
        value["repositories"][1]["runners"] = Value::Array(Vec::new());
        value["omitted_runners"] = 1.into();
    });
    let view = view_with(&status);
    assert_eq!(
        states(&view)[2],
        pair(Some("site-1-20261104033907412"), Some("GitHub: not shown"))
    );
    assert_eq!(
        view.window.footer.github[1],
        "GitHub's state cannot be shown for 1 runner: the agent's report is too large."
    );
    let two = github_of(|value| value["omitted_runners"] = 2.into());
    assert_eq!(
        view_with(&two).window.footer.github[1],
        "GitHub's state cannot be shown for 2 runners: the agent's report is too large."
    );
}

#[test]
fn a_long_or_hostile_job_name_is_plain_text_cut_to_120_code_points() {
    let long = "x".repeat(130);
    let status = github_of(|value| {
        let job = &mut value["repositories"][0]["runners"][0]["job"];
        job["workflow"] = "C\u{202E}I\u{0007}".into();
        job["name"] = long.clone().into();
    });
    let view = view_with(&status);
    let job = list(&view).pools[0].runners[0].job.clone().unwrap();
    let (workflow, name) = job.split_once(" · ").unwrap();
    assert_eq!(workflow, "CI");
    assert_eq!(name.chars().count(), 120);
    assert!(name.ends_with('…'));
}

#[test]
fn hidden_and_unreadable_job_names_are_said_on_the_pools_card() {
    let status = github_of(|value| {
        value["repositories"][0]["job_names"] = "hidden".into();
        value["repositories"][1]["job_names"] = "unreadable".into();
        value["repositories"][1]["job_names_cause"] = "not_found".into();
        value["repositories"][1]["job_names_retry_at"] = at(3, 56, 40).into();
    });
    let view = view_with(&status);
    assert_eq!(notes(&view, 0), [HIDDEN_NAMES]);
    assert_eq!(
        HIDDEN_NAMES,
        "Job names hidden: this repository's token has no Actions: read. Windows Runner Host says how to add it."
    );
    assert_eq!(
        notes(&view, 1),
        [
            "Job names could not be read: GitHub cannot find this repository with its token. | Last checked 03:51 · trying again at 03:56."
        ]
    );
    // the busy runners still read as running a job
    assert_eq!(states(&view)[0].1.as_deref(), Some("GitHub: running a job"));
}

#[test]
fn each_repository_cause_is_said_with_when_marshal_tries_again_and_the_states_keep_their_time() {
    for (word, text) in [
        (
            "token_rejected",
            "GitHub rejected this repository's token. Replace it on the Tokens tab.",
        ),
        (
            "not_found",
            "GitHub cannot find this repository with its token.",
        ),
        ("moved", "This repository has moved on GitHub."),
        ("unreachable", "GitHub could not be reached."),
        ("error", "GitHub answered with an error."),
        (
            "token_unreadable",
            "This repository's token cannot be read.",
        ),
    ] {
        let status = github_of(|value| {
            value["repositories"][0]["status"] = word.into();
            value["repositories"][0]["retry_at"] = at(3, 56, 0).into();
        });
        let view = view_with(&status);
        assert_eq!(
            notes(&view, 0),
            [format!(
                "{text} | Last checked 03:51 · trying again at 03:56."
            )],
            "{word}"
        );
        let row = &list(&view).pools[0].runners[0];
        assert_eq!(
            row.github.as_deref(),
            Some("GitHub: running a job"),
            "{word}"
        );
        assert_eq!(
            row.github_checked.as_deref(),
            Some("checked 03:51"),
            "{word}"
        );
    }
}

#[test]
fn a_token_cause_w1s_card_already_gives_is_not_said_twice() {
    // GitHub rejected the app pool's token at registration: W1's card says so, with
    // Replace Token
    let snapshot = load("token_rejected");
    let status = github_of(|value| {
        value["repositories"][0]["status"] = "token_rejected".into();
        value["repositories"][1]["status"] = "token_rejected".into();
    });
    let view =
        build(&Input::new(Connection::Connected, Some(&snapshot), now()).github(live(&status)));
    let app = &list(&view).pools[0];
    assert!(app.pill.is_some(), "W1's card gives the reason");
    assert!(app.github_notes.is_empty(), "{:?}", app.github_notes);
    // a pool whose card says nothing of its token gets W2's words
    assert_eq!(
        notes(&view, 1),
        [
            "GitHub rejected this repository's token. Replace it on the Tokens tab. | Last checked 03:51."
        ]
    );
}

#[test]
fn a_pool_without_a_stored_token_gets_no_github_state_or_notice() {
    let status = github_of(|value| {
        value["repositories"][0]["repository"] = "owner/docs".into();
        value["repositories"][0]["status"] = "error".into();
    });
    let view = view_with(&status);
    let docs = &list(&view).pools[2];
    assert!(docs.github_notes.is_empty());
    assert!(docs.runners.iter().all(|row| row.github.is_none()));
}

#[test]
fn the_budget_is_the_footers_first_line_and_its_words_follow_the_level() {
    let snapshot = load("running");
    let unknown = build(
        &Input::new(Connection::Connected, Some(&snapshot), now()).github(GithubFeed::Live {
            opened_ms: at(3, 50, 0),
            status: None,
        }),
    );
    assert_eq!(
        unknown.window.footer.github,
        ["GitHub requests: not known yet"]
    );

    let normal = view_with(&github_of(|_| {}));
    assert_eq!(
        normal.window.footer.github,
        ["GitHub requests: 4,210 of 5,000 left this hour · resets 04:05 · checked every 15\u{a0}s"]
    );

    let slowed = view_with(&github_of(|value| {
        value["budget"]["remaining"] = 1_200.into();
        value["budget"]["level"] = "slowed".into();
    }));
    assert_eq!(
        slowed.window.footer.github,
        [
            "GitHub requests: 1,200 of 5,000 left this hour · resets 04:05 · checks slowed to once a minute to save the budget"
        ]
    );
    assert!(
        slowed
            .banners()
            .iter()
            .all(|banner| banner.kind != BannerKind::GithubPaused)
    );
}

#[test]
fn a_pause_is_a_banner_and_the_states_keep_the_last_checks_time() {
    let view = view_with(&github_of(|value| {
        value["budget"]["remaining"] = 410.into();
        value["budget"]["level"] = "paused".into();
    }));
    let banner = view
        .banners()
        .iter()
        .find(|banner| banner.kind == BannerKind::GithubPaused)
        .unwrap();
    assert_eq!(banner.heading, "GitHub checks paused until 04:05");
    assert_eq!(
        banner.lines,
        ["410 of 5,000 requests left this hour. Runner states on this computer still update."]
    );
    assert_eq!(
        banner.announcement,
        "GitHub checks paused until 04:05: 410 of 5,000 requests left this hour. Runner states on this computer still update."
    );
    let row = &list(&view).pools[0].runners[0];
    assert_eq!(row.github_checked.as_deref(), Some("checked 03:51"));
}

#[test]
fn the_summary_line_counts_running_jobs_and_the_menu_and_tooltip_do_not() {
    let snapshot = load("running");
    let without = build(&Input::new(Connection::Connected, Some(&snapshot), now()));
    let status = github_of(|_| {});
    let with = view_with(&status);
    assert_eq!(
        list(&with).header.line,
        format!("{} · 2\u{a0}running jobs", list(&without).header.line)
    );
    assert_eq!(
        with.summary.spoken,
        format!("{} · 2 running jobs", with.summary.menu_line)
    );
    assert_eq!(with.menu, without.menu);
    assert_eq!(with.tooltip, without.tooltip);
    assert_eq!(with.icon, without.icon);
    let one = view_with(&github_of(|value| {
        value["repositories"][1]["runners"][0]["github"] = "idle".into();
    }));
    assert!(list(&one).header.line.ends_with(" · 1\u{a0}running job"));
}

#[test]
fn the_summary_line_keeps_counting_running_jobs_while_the_agent_drains() {
    let status = github_of(|_| {});
    let snapshot = crate::support::patched("running", |value| {
        value["agent"]["update"] = serde_json::json!({
            "version": "1.4.0", "waiting": 2, "deadline": at(9, 15, 0), "pid": 4242
        });
    });
    let view =
        build(&Input::new(Connection::Connected, Some(&snapshot), now()).github(live(&status)));
    assert_eq!(
        list(&view).header.line,
        "Updating to 1.4.0: waiting for 2\u{a0}runners to finish · 2\u{a0}running jobs"
    );
    // the announcement says the same words with plain spaces
    assert_eq!(
        view.summary.spoken,
        list(&view).header.line.replace('\u{a0}', " ")
    );
}

#[test]
fn github_status_unavailable_is_said_in_the_footer_and_no_state_shows() {
    let snapshot = load("running");
    for (feed, text) in [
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
        assert_eq!(view.window.footer.github, [text]);
        assert!(states(&view).iter().all(|(_, github)| github.is_none()));
    }
    let off = build(&Input::new(Connection::Connected, Some(&snapshot), now()));
    assert!(off.window.footer.github.is_empty());
}

#[test]
fn after_contact_is_lost_the_states_stay_and_open_run_is_not_offered() {
    let snapshot = load("running");
    let status = github_of(|_| {});
    let view = build(
        &Input::new(
            Connection::LostContact {
                last_heard_ms: at(3, 51, 50),
                cause: marshal_view::Cause::Dropped,
            },
            Some(&snapshot),
            now(),
        )
        .github(live(&status)),
    );
    assert!(list(&view).stale);
    let row = &list(&view).pools[0].runners[0];
    assert_eq!(row.github.as_deref(), Some("GitHub: running a job"));
    assert!(row.open_run.is_none());
}

#[test]
fn the_one_time_announcements_are_said_once_each_in_order_at_least_5_s_apart() {
    let snapshot = load("running");
    let mut tracker = Tracker::new();
    let normal = github_of(|_| {});
    let mut say = |status: &GithubStatus, clock| {
        let feed = GithubFeed::Live {
            opened_ms: at(3, 50, 0),
            status: Some(status),
        };
        tracker
            .update(Input::new(Connection::Connected, Some(&snapshot), clock).github(feed))
            .announced
    };
    // the first view is read with the page
    assert!(say(&normal, clock_at(3, 52, 0)).messages.is_empty());

    let worse = github_of(|value| {
        value["budget"]["level"] = "slowed".into();
        value["repositories"][0]["job_names"] = "hidden".into();
        value["repositories"][1]["status"] = "unreachable".into();
    });
    let first = say(&worse, clock_at(3, 52, 1));
    assert_eq!(
        first.messages,
        ["GitHub requests: checks slowed to once a minute to save the budget"]
    );
    assert_eq!(first.recheck_at_ms, Some(at(3, 52, 6)));
    assert!(
        say(&worse, clock_at(3, 52, 4)).messages.is_empty(),
        "not before 5 s"
    );
    assert_eq!(
        say(&worse, clock_at(3, 52, 6)).messages,
        [format!("Pool app: {HIDDEN_NAMES}")]
    );
    assert_eq!(
        say(&worse, clock_at(3, 52, 11)).messages,
        ["owner/site: GitHub could not be reached."]
    );
    assert!(
        say(&worse, clock_at(3, 53, 0)).messages.is_empty(),
        "each is said once"
    );

    let paused = github_of(|value| {
        value["budget"]["level"] = "paused".into();
        value["repositories"][0]["job_names"] = "hidden".into();
        value["repositories"][1]["status"] = "unreachable".into();
    });
    assert_eq!(
        say(&paused, clock_at(3, 53, 1)).messages,
        [
            "GitHub checks paused until 04:05: 4,210 of 5,000 requests left this hour. Runner states on this computer still update."
        ],
        "a pause is said by its banner, at once"
    );
    assert_eq!(
        say(&normal, clock_at(4, 5, 30)).messages,
        ["GitHub requests: checked every 15 s"]
    );
}

#[test]
fn a_cause_this_reader_does_not_know_gives_no_notice() {
    let status = github_of(|value| {
        value["repositories"][0]["status"] = "a_cause_added_later".into();
        value["repositories"][1]["job_names"] = "unreadable".into();
        value["repositories"][1]["job_names_cause"] = "another_new_cause".into();
    });
    let view = view_with(&status);
    assert!(notes(&view, 0).is_empty(), "{:?}", notes(&view, 0));
    assert_eq!(list(&view).pools[0].runners[0].github_checked, None);
    assert_eq!(
        notes(&view, 1),
        ["Job names could not be read: GitHub answered with an error. | Last checked 03:51."]
    );
}

#[test]
fn organisation_rows_match_their_own_group_and_name_without_a_job_link() {
    let mut snapshot = mixed_snapshot();
    let status = mixed_github(|_| {});
    let view =
        build(&Input::new(Connection::Connected, Some(&snapshot), now()).github(live(&status)));
    let repository = &list(&view).pools[0].runners[0];
    assert_eq!(repository.job.as_deref(), Some("CI · test (ubuntu-latest)"));
    assert_eq!(repository.open_run.as_ref().unwrap().label, "Open run");
    assert_eq!(repository.open_run.as_ref().unwrap().runner, "shared");
    assert_eq!(
        job_page(&snapshot, &status, "app", "shared").as_deref(),
        Some("https://github.com/owner/app/actions/runs/123/job/456")
    );
    let organization = &list(&view).pools[1];
    assert_eq!(
        organization
            .runners
            .iter()
            .map(|row| row.github.as_deref())
            .collect::<Vec<_>>(),
        [
            Some("GitHub: running a job"),
            Some("GitHub: offline"),
            Some("GitHub: idle")
        ]
    );
    assert_eq!(
        organization.runners[0].job.as_deref(),
        Some("Job not shown for organisation runners")
    );
    assert!(
        organization.runners[1..]
            .iter()
            .all(|row| row.job.is_none())
    );
    assert!(
        organization
            .runners
            .iter()
            .all(|row| row.open_run.is_none())
    );
    assert!(notes(&view, 1).is_empty());
    assert!(list(&view).header.line.ends_with(" · 2\u{a0}running jobs"));
    assert_eq!(
        list(&view).pools[0].runners[1].github.as_deref(),
        Some("GitHub: idle")
    );
    assert_eq!(job_page(&snapshot, &status, "site", "shared"), None);
    snapshot.pools[1].repository = "owner/app".to_string();
    assert_eq!(job_page(&snapshot, &status, "site", "shared"), None);
}

#[test]
fn organisation_freshness_and_held_values_follow_the_window_and_runner_state() {
    for (opened, since, word, level, expected, checked) in [
        (
            (3, 50, 0),
            (3, 39, 0),
            "ok",
            "normal",
            "GitHub: running a job",
            None,
        ),
        (
            (3, 51, 50),
            (3, 39, 0),
            "ok",
            "normal",
            "GitHub: checking…",
            None,
        ),
        (
            (3, 50, 0),
            (3, 51, 40),
            "ok",
            "normal",
            "GitHub: checking…",
            None,
        ),
        (
            (3, 51, 50),
            (3, 39, 0),
            "ok",
            "paused",
            "GitHub: running a job",
            Some("checked 03:51"),
        ),
        (
            (3, 51, 50),
            (3, 39, 0),
            "unreachable",
            "normal",
            "GitHub: running a job",
            Some("checked 03:51"),
        ),
        (
            (3, 51, 50),
            (3, 51, 40),
            "unreachable",
            "paused",
            "GitHub: checking…",
            None,
        ),
        (
            (3, 51, 50),
            (3, 39, 0),
            "new_cause",
            "normal",
            "GitHub: checking…",
            None,
        ),
    ] {
        let mut snapshot = mixed_snapshot();
        snapshot.pools[1].runners[0].since = at(since.0, since.1, since.2);
        let status = mixed_github(|value| {
            value["organizations"][3]["status"] = word.into();
            value["budget"]["level"] = level.into();
        });
        let view = build(
            &Input::new(Connection::Connected, Some(&snapshot), now()).github(GithubFeed::Live {
                opened_ms: at(opened.0, opened.1, opened.2),
                status: Some(&status),
            }),
        );
        let row = &list(&view).pools[1].runners[0];
        assert_eq!(
            row.github.as_deref(),
            Some(expected),
            "{word}, {level}, {opened:?}, {since:?}"
        );
        assert_eq!(row.github_checked.as_deref(), checked);
        assert_eq!(
            row.job.as_deref(),
            (expected == "GitHub: running a job")
                .then_some("Job not shown for organisation runners")
        );
        assert!(row.open_run.is_none());
    }
    let snapshot = mixed_snapshot();
    let status = mixed_github(|_| {});
    let stale = build(
        &Input::new(
            Connection::LostContact {
                last_heard_ms: at(3, 51, 50),
                cause: marshal_view::Cause::Dropped,
            },
            Some(&snapshot),
            now(),
        )
        .github(live(&status)),
    );
    assert!(list(&stale).stale);
    let row = &list(&stale).pools[1].runners[0];
    assert_eq!(row.github.as_deref(), Some("GitHub: running a job"));
    assert_eq!(
        row.job.as_deref(),
        Some("Job not shown for organisation runners")
    );
    assert!(
        list(&stale)
            .pools
            .iter()
            .flat_map(|pool| &pool.runners)
            .all(|row| row.open_run.is_none())
    );
}

#[test]
fn organisation_missing_unknown_and_omitted_values_do_not_borrow_repository_status() {
    let snapshot = mixed_snapshot();
    for (field, replacement, omitted, expected) in [
        (
            "organization",
            Value::from("absent-org"),
            0,
            "GitHub: checking…",
        ),
        (
            "runner_group",
            Value::from("absent-group"),
            0,
            "GitHub: checking…",
        ),
        ("checked_at", Value::Null, 0, "GitHub: checking…"),
        ("runners", serde_json::json!([]), 0, "GitHub: not listed"),
        ("runners", serde_json::json!([]), 1, "GitHub: not shown"),
        (
            "runners",
            serde_json::json!([{"name": "shared", "github": "new_state"}]),
            0,
            "GitHub: checking…",
        ),
    ] {
        let status = mixed_github(|value| {
            value["organizations"][3][field] = replacement;
            value["omitted_runners"] = omitted.into();
        });
        let view =
            build(&Input::new(Connection::Connected, Some(&snapshot), now()).github(live(&status)));
        let row = &list(&view).pools[1].runners[0];
        assert_eq!(
            row.github.as_deref(),
            Some(expected),
            "{field}, omitted {omitted}"
        );
        assert!(row.job.is_none());
        assert!(row.open_run.is_none());
        assert!(notes(&view, 1).is_empty());
    }
    let mut snapshot = snapshot;
    snapshot.pools[1].has_token = false;
    let status =
        mixed_github(|value| value["organizations"][3]["status"] = "token_rejected".into());
    let view =
        build(&Input::new(Connection::Connected, Some(&snapshot), now()).github(live(&status)));
    assert!(notes(&view, 1).is_empty());
    assert!(
        list(&view).pools[1]
            .runners
            .iter()
            .all(|row| row.github.is_none())
    );
}

#[test]
fn organisation_notices_name_the_organisation_and_keep_token_causes_single() {
    let snapshot = mixed_snapshot();
    for (word, text) in [
        (
            "token_rejected",
            "GitHub rejected this organisation's token. Replace it on the Tokens tab.",
        ),
        (
            "token_unreadable",
            "This organisation's token cannot be read.",
        ),
        (
            "not_found",
            "GitHub cannot find this organisation with its token.",
        ),
        ("moved", "This organisation has moved on GitHub."),
        ("unreachable", "GitHub could not be reached."),
        ("error", "GitHub answered with an error."),
    ] {
        let status = mixed_github(|value| value["organizations"][3]["status"] = word.into());
        let view =
            build(&Input::new(Connection::Connected, Some(&snapshot), now()).github(live(&status)));
        assert_eq!(notes(&view, 1), [format!("{text} | Last checked 03:51.")]);
        let attention = list(&view).pools[1].github_notes[0]
            .attention
            .as_ref()
            .unwrap();
        assert_eq!(
            attention.key,
            format!("github:organization:example-org:build:{word}")
        );
        assert_eq!(attention.text, format!("example-org: {text}"));
        let row = &list(&view).pools[1].runners[0];
        assert_eq!(row.github_checked.as_deref(), Some("checked 03:51"));
    }
    let mut rejected = load("token_rejected");
    rejected.pools[0].repository.clear();
    rejected.pools[0].organization = Some("example-org".to_string());
    rejected.pools[0].runner_group = Some("build".to_string());
    for word in ["token_rejected", "token_unreadable"] {
        let status = mixed_github(|value| value["organizations"][3]["status"] = word.into());
        let view =
            build(&Input::new(Connection::Connected, Some(&rejected), now()).github(live(&status)));
        assert!(list(&view).pools[0].pill.is_some());
        assert!(notes(&view, 0).is_empty());
    }
}

/// a subscribed scale-set scope deliberately has no repository display entry.
fn demand_status(change: impl FnOnce(&mut Value)) -> GithubStatus {
    let mut value = load_json("github/on_demand");
    change(&mut value);
    serde_json::from_value(value).expect("a scale-set status")
}

#[test]
fn on_demand_cards_show_all_six_listener_states_and_keep_always_on_controls() {
    let snapshot = load("on_demand");
    let status = demand_status(|_| {});
    let view =
        build(&Input::new(Connection::Connected, Some(&snapshot), now()).github(live(&status)));
    let cards = &list(&view).pools;
    let lines: Vec<&str> = cards
        .iter()
        .filter_map(|card| {
            card.on_demand
                .as_ref()
                .map(|listener| listener.line.as_str())
        })
        .collect();
    assert_eq!(
        lines,
        [
            "On demand · axpc-linux · Listening · 0 assigned",
            "On demand · axpc-shared · Another listener",
            "On demand · axpc-labels · Rejected",
            "On demand · axpc-store · Token store error",
            "On demand · axpc-retry · Backing off",
            "On demand · axpc-stopped · Stopped",
        ]
    );
    assert_eq!(
        cards[2].on_demand.as_ref().unwrap().detail.as_deref(),
        Some("scale-set label mismatch"),
        "a label mismatch invents no HTTP status"
    );
    assert_eq!(
        cards[3].on_demand.as_ref().unwrap().detail.as_deref(),
        Some("Token store: needs_user · code 1312")
    );
    assert_eq!(
        cards[4].on_demand.as_ref().unwrap().detail.as_deref(),
        Some("service could not be reached")
    );
    assert_eq!(
        cards[5].on_demand.as_ref().unwrap().detail.as_deref(),
        Some(
            "runner removal not confirmed · Cleanup incomplete · Runner 1: axpc-stopped-1-20261104031522114 (GitHub ID 42)"
        )
    );
    let without = crate::support::patched("on_demand", |value| {
        for pool in value["pools"].as_array_mut().unwrap() {
            pool.as_object_mut().unwrap().remove("on_demand");
        }
    });
    let baseline =
        build(&Input::new(Connection::Connected, Some(&without), now()).github(live(&status)));
    assert_eq!(cards[6], list(&baseline).pools[6]);
    assert!(cards[6].on_demand.is_none());
    assert_eq!(list(&view).header.controls, list(&baseline).header.controls);
    // only the count differs: the on-demand pools leave it, and the baseline, which has
    // them as always-on pools, counts their slots too; five of the listeners do not
    // listen, which the phrase says
    assert_eq!(view.menu.items, baseline.menu.items);
    assert_eq!(
        view.menu.summary,
        "1 of 1 runners up, 5 on-demand pools not listening"
    );
    assert_eq!(baseline.menu.summary, "1 of 7 runners up");
    assert_eq!(
        view.tooltip,
        "Marshal: 1 of 1 runners up, 5 on-demand pools not listening"
    );
    assert_eq!(baseline.tooltip, "Marshal: 1 of 7 runners up");
}

/// the reasons the agent reports are the `Display` of its scale-set client's error, which
/// already says the status or the refused host the snapshot also carries separately.
#[test]
fn a_listener_detail_says_each_status_and_host_once() {
    let detail_of = |change: &dyn Fn(&mut Value)| {
        let snapshot = crate::support::patched("on_demand", |value| {
            let info = &mut value["pools"][2]["on_demand"];
            for key in ["status", "refused_host", "reason"] {
                info[key] = Value::Null;
            }
            change(info);
        });
        let view = crate::support::view_of(&snapshot);
        let listener = list(&view).pools[2].on_demand.clone().unwrap();
        assert_eq!(listener.line, "On demand · axpc-labels · Rejected");
        listener.detail
    };
    for (reason, status) in [
        ("rejected by GitHub (403)", 403),
        ("rejected by GitHub (401)", 401),
        ("scale set, session or runner not found (404)", 404),
        ("scale-set service failure (502)", 502),
    ] {
        assert_eq!(
            detail_of(&|info| {
                info["reason"] = reason.into();
                info["status"] = status.into();
            }),
            Some(reason.to_string())
        );
    }
    assert_eq!(
        detail_of(&|info| {
            info["reason"] = "rejected by GitHub: refused host: service.example.invalid".into();
            info["refused_host"] = "service.example.invalid".into();
        }),
        Some("rejected by GitHub: refused host: service.example.invalid".to_string())
    );
    // a reason without the status or host leaves them to be added
    assert_eq!(
        detail_of(&|info| {
            info["reason"] = "scale-set label mismatch".into();
            info["status"] = 403.into();
        }),
        Some("scale-set label mismatch · HTTP 403".to_string())
    );
    assert_eq!(
        detail_of(&|info| {
            info["status"] = 403.into();
            info["refused_host"] = "service.example.invalid".into();
        }),
        Some("HTTP 403 · Refused host: service.example.invalid".to_string())
    );
    // a different status in the reason does not stand for the one in the snapshot
    assert_eq!(
        detail_of(&|info| {
            info["reason"] = "rejected by GitHub (401)".into();
            info["status"] = 403.into();
        }),
        Some("rejected by GitHub (401) · HTTP 403".to_string())
    );
}

#[test]
fn assigned_demand_distinguishes_unknown_zero_and_nonzero_statistics() {
    let snapshot = load("on_demand");
    for (assigned, suffix) in [
        (Value::Null, ""),
        (0.into(), " · 0 assigned"),
        (3.into(), " · 3 assigned"),
    ] {
        let status = demand_status(|value| value["scale_sets"][0]["assigned"] = assigned);
        let view =
            build(&Input::new(Connection::Connected, Some(&snapshot), now()).github(live(&status)));
        assert_eq!(
            list(&view).pools[0].on_demand.as_ref().unwrap().line,
            format!("On demand · axpc-linux · Listening{suffix}")
        );
    }
}

#[test]
fn assigned_count_requires_subscription_contact_and_all_three_identity_fields() {
    let snapshot = load("on_demand");
    let status = demand_status(|_| {});
    for feed in [
        GithubFeed::Off,
        GithubFeed::Unavailable,
        GithubFeed::UnavailableForNow,
        GithubFeed::Live {
            opened_ms: at(3, 50, 0),
            status: None,
        },
    ] {
        let view = build(&Input::new(Connection::Connected, Some(&snapshot), now()).github(feed));
        assert_eq!(
            list(&view).pools[0].on_demand.as_ref().unwrap().line,
            "On demand · axpc-linux · Listening"
        );
    }
    let stale = build(
        &Input::new(
            Connection::LostContact {
                last_heard_ms: at(3, 51, 50),
                cause: marshal_view::Cause::Dropped,
            },
            Some(&snapshot),
            now(),
        )
        .github(live(&status)),
    );
    assert!(list(&stale).stale);
    assert_eq!(
        list(&stale).pools[0].on_demand.as_ref().unwrap().line,
        "On demand · axpc-linux · Listening"
    );
    assert!(
        !stale
            .attention
            .iter()
            .any(|item| item.key.starts_with("listener:"))
    );
    for (field, wrong) in [
        ("pool", "axpc-linux"),
        ("repository", "owner/other"),
        ("name", "axpc-linux-other"),
    ] {
        let status = demand_status(|value| value["scale_sets"][0][field] = wrong.into());
        let view =
            build(&Input::new(Connection::Connected, Some(&snapshot), now()).github(live(&status)));
        assert_eq!(
            list(&view).pools[0].on_demand.as_ref().unwrap().line,
            "On demand · axpc-linux · Listening",
            "mismatched {field}"
        );
    }
    let empty = demand_status(|value| value["scale_sets"] = serde_json::json!([]));
    let view =
        build(&Input::new(Connection::Connected, Some(&snapshot), now()).github(live(&empty)));
    assert_eq!(
        list(&view).pools[0].on_demand.as_ref().unwrap().line,
        "On demand · axpc-linux · Listening"
    );
    let case_only = demand_status(|value| {
        value["scale_sets"][0]["repository"] = "OWNER/APP".into();
        value["scale_sets"][0]["name"] = "AXPC-LINUX".into();
    });
    let view =
        build(&Input::new(Connection::Connected, Some(&snapshot), now()).github(live(&case_only)));
    assert!(
        list(&view).pools[0]
            .on_demand
            .as_ref()
            .unwrap()
            .line
            .ends_with(" · 0 assigned")
    );
}

#[test]
fn refusal_store_and_cleanup_details_are_sanitized_and_unknown_states_are_not_success() {
    let snapshot = crate::support::patched("on_demand", |value| {
        let listener = &mut value["pools"][2]["on_demand"];
        listener["reason"] = format!("refused {}{}\u{202e}\u{7}", "ghp_", "x".repeat(24)).into();
        listener["status"] = 403.into();
        listener["refused_host"] = "lookalike.example.invalid\u{202e}".into();
        listener["cleanup_incomplete"] = true.into();
        value["pools"][0]["on_demand"]["state"] = "ready_in_a_future_version".into();
    });
    let view = crate::support::view_of(&snapshot);
    assert_eq!(
        list(&view).pools[2]
            .on_demand
            .as_ref()
            .unwrap()
            .detail
            .as_deref(),
        Some(
            "refused <token> · HTTP 403 · Refused host: lookalike.example.invalid · Cleanup incomplete"
        )
    );
    assert_eq!(
        list(&view).pools[0].on_demand.as_ref().unwrap().line,
        "On demand · axpc-linux · Unknown listener state: Ready in a future version"
    );
    for kind in ["needs_user", "access_refused", "other"] {
        let snapshot = crate::support::patched("on_demand", |value| {
            value["pools"][3]["on_demand"]["store_error_kind"] = kind.into();
        });
        let view = crate::support::view_of(&snapshot);
        assert_eq!(
            list(&view).pools[3].on_demand.as_ref().unwrap().detail,
            Some(format!("Token store: {kind} · code 1312"))
        );
    }
}

#[test]
fn listener_changes_are_announced_once_and_assigned_count_changes_are_silent() {
    let mut snapshot = load("on_demand");
    let mut status = demand_status(|_| {});
    let mut tracker = Tracker::new();
    let baseline = tracker.update(
        Input::new(Connection::Connected, Some(&snapshot), clock_at(3, 52, 0))
            .github(live(&status)),
    );
    assert!(baseline.announced.messages.is_empty());
    for (index, (state, text)) in [
        ("another_listener", "Another listener"),
        ("rejected", "Rejected"),
        ("store_error", "Token store error"),
        ("backing_off", "Backing off"),
        ("stopped", "Stopped"),
        ("listening", "Listening"),
    ]
    .into_iter()
    .enumerate()
    {
        snapshot.pools[0].on_demand.as_mut().unwrap().state = state.to_string();
        let seconds = u64::try_from(index).unwrap() * 2 + 1;
        let changed = tracker.update(
            Input::new(
                Connection::Connected,
                Some(&snapshot),
                clock_at(3, 52, seconds),
            )
            .github(live(&status)),
        );
        assert_eq!(
            changed.announced.messages,
            [format!("Pool app: On demand · axpc-linux · {text}")]
        );
        let repeated = tracker.update(
            Input::new(
                Connection::Connected,
                Some(&snapshot),
                clock_at(3, 52, seconds + 1),
            )
            .github(live(&status)),
        );
        assert!(repeated.announced.messages.is_empty());
    }
    for assigned in [None, Some(0), Some(9)] {
        status.scale_sets[0].assigned = assigned;
        let count_only = tracker.update(
            Input::new(Connection::Connected, Some(&snapshot), clock_at(3, 53, 0))
                .github(live(&status)),
        );
        assert!(count_only.announced.messages.is_empty());
    }
}

/// a native macOS pool's job VM, which GitHub does not list.
const MAC_VM: &str = "marshal-job-native-1-20261104033000000";
/// the name that pool's runner registers under, which GitHub lists.
const MAC_REGISTERED: &str = "native-1-20261104033000000";

fn native_pool_status(listed: &str, github: &str) -> GithubStatus {
    github_of(|value| {
        value["repositories"] = serde_json::json!([{
            "repository": "owner/app",
            "checked_at": at(3, 51, 40),
            "status": "ok",
            "job_names": "shown",
            "runners": [{
                "name": listed,
                "github": github,
                "job": if github == "busy" {
                    serde_json::json!({"workflow": "CI", "name": "build", "run_id": 7, "job_id": 8})
                } else {
                    Value::Null
                },
            }],
        }]);
    })
}

fn native_runner_github(snapshot: &Snapshot, status: &GithubStatus) -> Option<String> {
    let view =
        build(&Input::new(Connection::Connected, Some(snapshot), now()).github(live(status)));
    let pool = list(&view)
        .pools
        .iter()
        .find(|card| card.name == "native")
        .expect("the native pool");
    pool.runners[0].github.clone()
}

#[test]
fn a_native_macos_runner_is_matched_by_its_registered_name_not_its_job_vms() {
    let snapshot = patched("on_demand_mac", |value| {
        value["pools"][2]["runners"][0]["registered_name"] = MAC_REGISTERED.into();
    });
    let status = native_pool_status(MAC_REGISTERED, "idle");
    assert_eq!(
        native_runner_github(&snapshot, &status).as_deref(),
        Some("GitHub: idle")
    );
    // the VM's name is not the runner's, so a list holding only that finds nothing
    let by_vm = native_pool_status(MAC_VM, "idle");
    assert_eq!(
        native_runner_github(&snapshot, &by_vm).as_deref(),
        Some("GitHub: not listed")
    );
}

#[test]
fn a_busy_native_macos_runner_offers_its_job_under_its_registered_name() {
    let snapshot = patched("on_demand_mac", |value| {
        value["pools"][2]["runners"][0]["registered_name"] = MAC_REGISTERED.into();
    });
    let status = native_pool_status(MAC_REGISTERED, "busy");
    let view =
        build(&Input::new(Connection::Connected, Some(&snapshot), now()).github(live(&status)));
    let open = list(&view)
        .pools
        .iter()
        .find(|card| card.name == "native")
        .and_then(|card| card.runners[0].open_run.as_ref())
        .expect("an Open run link");
    assert_eq!(open.runner, MAC_REGISTERED);
    let page = "https://github.com/owner/app/actions/runs/7/job/8";
    assert_eq!(
        job_page(&snapshot, &status, "native", MAC_REGISTERED).as_deref(),
        Some(page)
    );
    assert_eq!(job_page(&snapshot, &status, "native", MAC_VM), None);
}

#[test]
fn a_runner_row_without_a_registered_name_is_matched_by_its_workload_as_before() {
    let snapshot = load("on_demand_mac");
    let status = native_pool_status(MAC_VM, "idle");
    assert_eq!(
        native_runner_github(&snapshot, &status).as_deref(),
        Some("GitHub: idle")
    );
    let by_registered = native_pool_status(MAC_REGISTERED, "idle");
    assert_eq!(
        native_runner_github(&snapshot, &by_registered).as_deref(),
        Some("GitHub: not listed")
    );
}

#[test]
fn a_runner_waiting_for_its_vms_deletion_gets_no_github_row_label_or_running_job() {
    // GitHub lists the VM's name as a busy runner, which the row must not borrow: the
    // slot holds no registration while its VM waits to be deleted
    let status = native_pool_status(MAC_VM, "busy");
    let running = load("on_demand_mac");
    let waiting = patched("on_demand_mac", |value| {
        value["pools"][2]["runners"][0]["state"] = "waiting_for_vm_deletion".into();
    });
    let view_of = |snapshot: &Snapshot| {
        build(&Input::new(Connection::Connected, Some(snapshot), now()).github(live(&status)))
    };

    let before = view_of(&running);
    let row = &list(&before).pools[2].runners[0];
    assert_eq!(row.github.as_deref(), Some("GitHub: running a job"));
    assert!(list(&before).header.line.contains("running job"));

    let after = view_of(&waiting);
    let row = &list(&after).pools[2].runners[0];
    assert_eq!(
        row.state,
        format!("Waiting for the deletion of VM {MAC_VM}")
    );
    assert_eq!(row.github, None);
    assert_eq!(row.github_checked, None);
    assert_eq!(row.job, None);
    assert_eq!(row.open_run, None);
    assert!(!row.label.contains("GitHub"), "{}", row.label);
    assert!(!list(&after).header.line.contains("running job"));
    assert!(!after.summary.spoken.contains("running job"));
    assert_eq!(job_page(&waiting, &status, "native", MAC_VM), None);
}

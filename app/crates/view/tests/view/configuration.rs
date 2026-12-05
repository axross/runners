//! the window's wording for K1's configuration: a migration of `config.json`, the
//! last valid configuration while `config.toml` cannot be used, a migration that
//! failed, and one that waits for the next start.

use serde_json::json;

use crate::support::*;

const PATH: &str = r"C:\Users\<user>\AppData\Local\marshal\config.toml";

/// `running` with its configuration part replaced.
fn running_with(configuration: serde_json::Value) -> marshal_cli::agent::snapshot::Snapshot {
    patched("running", |value| {
        let mut configuration = configuration;
        configuration["path"] = PATH.into();
        value["configuration"] = configuration;
    })
}

/// the footer's warnings that are not the image's.
fn configuration_warnings(view: &marshal_view::View) -> Vec<String> {
    view.window
        .footer
        .warnings
        .iter()
        .filter(|warning| !warning.contains("runner 2.338.2"))
        .cloned()
        .collect()
}

#[test]
fn the_footer_says_when_config_json_was_migrated_and_that_it_is_no_longer_read() {
    let view = view_of(&running_with(json!({
        "status": "valid",
        "in_use": { "source": "file", "read_at": at(3, 15, 0) },
        "migration": { "state": "migrated", "at": at(3, 15, 0) }
    })));
    assert_eq!(
        view.window.footer.configuration,
        format!(
            "Configuration: {PATH}, migrated from config.json today 03:15; \
             config.json is no longer read"
        )
    );
    assert!(configuration_warnings(&view).is_empty());
}

#[test]
fn a_file_with_problems_warns_that_the_last_valid_configuration_runs() {
    let view = view_of(&running_with(json!({
        "status": "invalid",
        "problems": ["line 9: pool[0].runners: must be an integer from 1 to 16"],
        "in_use": { "source": "last_valid", "read_at": at(1, 5, 0) }
    })));
    assert_eq!(
        configuration_warnings(&view),
        [
            "Warning: config.toml is not valid (line 9: pool[0].runners: must be an integer \
          from 1 to 16), so Marshal runs the configuration it read today 01:05. Fix the \
          file, then choose Stop All and Start All."
        ]
    );
    // the agent runs, so no banner says it is stopped
    assert!(
        view.banners()
            .iter()
            .all(|banner| !banner.heading.starts_with("Stopped"))
    );
}

#[test]
fn a_missing_file_beside_config_json_warns_and_says_how_the_migration_runs() {
    let view = view_of(&running_with(json!({
        "status": "missing",
        "in_use": { "source": "last_valid", "read_at": at(1, 5, 0) },
        "migration": { "state": "pending" }
    })));
    assert_eq!(
        configuration_warnings(&view),
        [
            "Warning: config.toml is missing, so Marshal runs the configuration it read \
             today 01:05. Fix the file, then quit Marshal and launch it again.",
            "Marshal migrates config.json when it next starts: quit Marshal and launch it again."
        ]
    );
}

#[test]
fn a_migration_that_could_not_write_warns_that_config_json_runs() {
    let view = view_of(&running_with(json!({
        "status": "missing",
        "in_use": { "source": "json", "read_at": at(3, 15, 0) },
        "migration": {
            "state": "failed",
            "reason": "config.toml was not written: could not create config.toml: permission denied"
        }
    })));
    assert_eq!(
        configuration_warnings(&view),
        [
            "Warning: config.toml was not written: could not create config.toml: permission \
          denied. Marshal runs the configuration of config.json until it next starts, and \
          tries again then."
        ]
    );
}

#[test]
fn a_config_toml_that_appeared_after_a_failed_migration_is_named_with_its_problems() {
    let view = view_of(&running_with(json!({
        "status": "invalid",
        "problems": ["line 3: image_name: must be a string"],
        "in_use": { "source": "json", "read_at": at(1, 5, 0) }
    })));
    assert_eq!(
        configuration_warnings(&view),
        [
            "Warning: config.toml is not valid (line 3: image_name: must be a string), so \
          Marshal runs the configuration of config.json it read today 01:05. Fix the file, \
          then choose Stop All and Start All."
        ]
    );
}

#[test]
fn a_stop_while_config_json_runs_after_a_failed_write_does_not_blame_config_json() {
    let snapshot = patched("stopped_invalid_configuration", |value| {
        value["configuration"]["in_use"] = json!({ "source": "json", "read_at": at(1, 5, 0) });
        value["configuration"]["migration"] = json!({
            "state": "failed",
            "reason": "config.toml was not written: could not create config.toml: permission denied"
        });
    });
    let banner = first_banner(&view_of(&snapshot)).clone();
    assert_eq!(banner.heading, "Stopped: the configuration is not valid");
}

#[test]
fn no_configuration_with_a_pending_migration_says_to_launch_marshal_again() {
    let snapshot = patched("stopped_no_configuration", |value| {
        value["configuration"]["status"] = "missing".into();
        value["configuration"]["migration"] = json!({ "state": "pending" });
    });
    let view = view_of(&snapshot);
    let banner = first_banner(&view);
    assert_eq!(banner.heading, "Stopped: there is no configuration");
    assert_eq!(
        banner.lines[1],
        "Marshal migrates config.json when it next starts: quit Marshal and launch it again."
    );
}

#[test]
fn a_config_json_refused_at_its_migration_is_named_with_its_problems() {
    let snapshot = patched("stopped_invalid_configuration", |value| {
        value["configuration"]["status"] = "missing".into();
        value["configuration"]["migration"] = json!({
            "state": "failed",
            "reason": "config.json is not valid, so it was not migrated"
        });
    });
    let view = view_of(&snapshot);
    let banner = first_banner(&view);
    assert_eq!(
        banner.heading,
        "Stopped: config.json is not valid, so it was not migrated"
    );
    assert_eq!(
        banner.lines,
        [
            "repositories[1].slots: must be an integer from 1 to 16",
            r"Fix C:\Users\<user>\AppData\Local\marshal\config.json, then quit Marshal and launch it again."
        ]
    );
}

#[test]
fn editing_is_offered_only_with_the_methods_and_reports_transition_and_migration_limits() {
    use marshal_view::{Connection, Input, build};
    let running = load("running");
    let input = Input::new(Connection::Connected, Some(&running), now());
    assert!(build(&input).window.editor.is_none());
    let available = build(&input.editor(true)).window.editor.unwrap();
    assert!(available.reason.is_none());
    assert!(available.read_reason.is_none());
    for name in ["resuming", "stopping", "building", "quitting", "restarting"] {
        let snapshot = load(name);
        let editor = build(&Input::new(Connection::Connected, Some(&snapshot), now()).editor(true))
            .window
            .editor
            .unwrap();
        assert!(editor.reason.is_some(), "{name}");
        assert!(editor.read_reason.is_none(), "{name}");
    }
    let snapshot = running_with(json!({
        "status": "valid", "migration": {"state": "pending"}
    }));
    let editor = build(&Input::new(Connection::Connected, Some(&snapshot), now()).editor(true))
        .window
        .editor
        .unwrap();
    assert!(editor.reason.unwrap().contains("migration"));
    let invalid = running_with(json!({
        "status": "invalid",
        "problems": ["line 9: pool[0].runners: must be an integer from 1 to 16"],
        "in_use": { "source": "last_valid", "read_at": at(1, 5, 0) }
    }));
    let view = build(&Input::new(Connection::Connected, Some(&invalid), now()).editor(true));
    assert_eq!(
        configuration_warnings(&view),
        [
            "Warning: config.toml is not valid (line 9: pool[0].runners: must be an integer \
         from 1 to 16), so Marshal runs the configuration it read today 01:05. Fix the \
         file, then choose Reload config.toml."
        ]
    );
}

#[test]
fn the_editor_fields_follow_each_hosts_schema_without_tokens_or_lifecycle() {
    use marshal_cli::profile::Profile;
    use marshal_view::{Connection, editor_access};
    let running = load("running");
    let windows = editor_access(Profile::Axpc, Connection::Connected, Some(&running));
    let mac = editor_access(Profile::Axmc, Connection::Connected, Some(&running));
    assert!(
        windows
            .settings
            .iter()
            .all(|f| !f.key.starts_with("budget"))
    );
    assert!(mac.settings.iter().any(|f| f.key == "budget.disk_gb"));
    assert!(windows.pool.iter().all(|f| f.key != "disk_gb"));
    assert!(mac.pool.iter().any(|f| f.key == "disk_gb"));
    assert_eq!(
        windows
            .volume
            .iter()
            .map(|f| f.key.as_str())
            .collect::<Vec<_>>(),
        ["suffix", "mount_path"]
    );
    assert!(mac.volume.is_empty());
    for model in [windows, mac] {
        assert!(
            model
                .settings
                .iter()
                .chain(&model.pool)
                .all(|f| !f.key.contains("token")
                    && !f.key.contains("lifecycle")
                    && f.key != "schema_version")
        );
    }
}

#[test]
fn an_unset_pool_value_says_what_the_agent_reads_it_as_on_each_host() {
    use marshal_cli::profile::Profile;
    use marshal_view::{Connection, EditorField, editor_access};
    let running = load("running");
    let absent = |profile, key: &str| {
        let access = editor_access(profile, Connection::Connected, Some(&running));
        let field: &EditorField = access
            .pool
            .iter()
            .find(|field| field.key == key)
            .expect("the host offers the field");
        field.absent.clone()
    };
    // both hosts spell the organisation the way the rest of the window does
    for profile in [Profile::Axpc, Profile::Axmc] {
        assert_eq!(
            absent(profile, "repository"),
            "Not set — owner/name, unless the pool names an organisation"
        );
    }
    // a Windows pool is Linux only, and requires its runners
    assert_eq!(absent(Profile::Axpc, "runners"), "Not set — required");
    assert_eq!(absent(Profile::Axpc, "cpus"), "Not set — 2");
    assert_eq!(absent(Profile::Axpc, "memory_gb"), "Not set — 8");
    // a Mac pool is macOS or Linux, which default differently
    assert_eq!(
        absent(Profile::Axmc, "runners"),
        "Not set — 1 for macOS, 2 for Linux"
    );
    assert_eq!(
        absent(Profile::Axmc, "cpus"),
        "Not set — 4 for macOS, 2 for Linux"
    );
    assert_eq!(absent(Profile::Axmc, "memory_gb"), "Not set — 8");
    assert_eq!(
        absent(Profile::Axmc, "disk_gb"),
        "Not set — 50 for macOS, required for Linux"
    );
}

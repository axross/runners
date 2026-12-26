//! the catalogue lists exactly the methods and topics of this version, and its
//! schemas agree with how the types are written and read.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::collections::BTreeMap;
use std::num::NonZeroU64;

use crewshed_client::catalogue::{Description, describe};
use crewshed_client::envelope::MAX_ID_CHARS;
use crewshed_client::error::{Category, ErrorData, Problem, ReasonCode, StoreFault};
use crewshed_client::event::{Changes, Content, Removals, Update};
use crewshed_client::loss::{Accept, Evidence, Loss, RunnerRef};
use crewshed_client::operation::{CancelledBy, Operation, OperationState, Progress, Report};
use crewshed_client::params::{
    CancelParams, ClientInfo, HelloParams, NoParams, OperationParams, ParamError, Params,
    RemoveTokenParams, SetTokenParams, StartForm, StartParams, StateWaitParams, StopMode,
    StopParams, SubscribeParams, Topic, UnsubscribeParams, decode,
};
use crewshed_client::result::{
    CoreStatus, Empty, Hello, OneOperation, Operations, OrPreview, Subscribed, TokenChanged, Tokens,
};
use crewshed_client::state::{
    Activity, Configuration, DiagnosticContainer, DiagnosticFinding, Diagnostics, InUse, Leftover,
    Migration, OnDemand, PendingRegistration, Pool, Removed, Runner, Runners, State, StopReason,
};
use crewshed_client::token::{Owner, Token, TokenEntry, TokenError};
use regex::Regex;
use serde::Serialize;
use serde_json::{Value, json};

/// what is wrong with `value` under `schema`, whose references are in `root`. it
/// knows the keywords the catalogue uses and fails on any other, and it takes no
/// property that a schema with properties does not declare.
fn wrong(root: &Value, schema: &Value, value: &Value) -> Result<(), String> {
    let mut declared = Vec::new();
    check(root, schema, value, &mut declared)?;
    let Some(object) = value.as_object() else {
        return Ok(());
    };
    // a schema that says nothing takes anything, such as a schema within `describe`.
    let says_nothing = match schema {
        Value::Object(rules) => rules.keys().all(|keyword| keyword == "description"),
        _ => schema == &Value::Bool(true),
    };
    match object.keys().find(|key| !declared.contains(*key)) {
        Some(key) if !says_nothing => Err(format!("{key} is not declared")),
        _ => Ok(()),
    }
}

/// checks `value` and collects the property names `schema` and its parts declare.
fn check(
    root: &Value,
    schema: &Value,
    value: &Value,
    declared: &mut Vec<String>,
) -> Result<(), String> {
    let Some(rules) = schema.as_object() else {
        return match schema {
            Value::Bool(true) => Ok(()),
            _ => Err(format!("{value} is refused")),
        };
    };
    let fail = |why: &str| Err(format!("{why}: {value}"));
    for (keyword, rule) in rules {
        match keyword.as_str() {
            "$schema" | "$defs" | "title" | "description" | "format" | "default" | "writeOnly"
            | "then" => {}
            "if" => {
                if check(root, rule, value, &mut Vec::new()).is_ok() {
                    check(root, &rules["then"], value, declared)?;
                }
            }
            "$ref" => {
                let name = rule.as_str().unwrap().strip_prefix("#/$defs/").unwrap();
                check(root, &root["$defs"][name], value, declared)?;
            }
            "type" => {
                let names: Vec<&str> = match rule {
                    Value::Array(names) => names.iter().filter_map(Value::as_str).collect(),
                    name => vec![name.as_str().unwrap()],
                };
                let is = |name: &str| match name {
                    "null" => value.is_null(),
                    "boolean" => value.is_boolean(),
                    "integer" => value.is_u64() || value.is_i64(),
                    "string" => value.is_string(),
                    "array" => value.is_array(),
                    "object" => value.is_object(),
                    other => panic!("unknown type {other}"),
                };
                if !names.into_iter().any(is) {
                    return fail("wrong type");
                }
            }
            "properties" => {
                for (name, rule) in rule.as_object().unwrap() {
                    declared.push(name.clone());
                    if let Some(value) = value.get(name) {
                        wrong(root, rule, value).map_err(|why| format!("{name}: {why}"))?;
                    }
                }
            }
            "required" => {
                if value.is_object()
                    && let Some(name) = rule
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|name| value.get(name.as_str().unwrap()).is_none())
                {
                    return fail(&format!("no {name}"));
                }
            }
            "additionalProperties" => {
                assert_eq!(rule, &Value::Bool(false));
                let known = rules.get("properties").and_then(Value::as_object);
                if let Some(object) = value.as_object()
                    && object
                        .keys()
                        .any(|key| known.is_none_or(|known| !known.contains_key(key)))
                {
                    return fail("an additional property");
                }
            }
            "items" => {
                for item in value.as_array().into_iter().flatten() {
                    wrong(root, rule, item)?;
                }
            }
            "enum" => {
                if !rule.as_array().unwrap().contains(value) {
                    return fail("not in the enum");
                }
            }
            "const" => {
                if rule != value {
                    return fail("not the constant");
                }
            }
            "oneOf" | "anyOf" => {
                let mut matched = 0;
                for part in rule.as_array().unwrap() {
                    let mut names = Vec::new();
                    if check(root, part, value, &mut names).is_ok() {
                        matched += 1;
                        declared.extend(names);
                    }
                }
                if matched == 0 || (keyword == "oneOf" && matched > 1) {
                    return fail(&format!("{matched} of {keyword}"));
                }
            }
            "minimum" => {
                if value.as_i64().is_some_and(|n| n < rule.as_i64().unwrap()) {
                    return fail("below the minimum");
                }
            }
            "maximum" => {
                if value.as_u64().is_some_and(|n| n > rule.as_u64().unwrap()) {
                    return fail("above the maximum");
                }
            }
            "minLength" => {
                let least = usize::try_from(rule.as_u64().unwrap()).unwrap();
                if value.as_str().is_some_and(|s| s.chars().count() < least) {
                    return fail("too short");
                }
            }
            "maxLength" => {
                let most = usize::try_from(rule.as_u64().unwrap()).unwrap();
                if value.as_str().is_some_and(|s| s.chars().count() > most) {
                    return fail("too long");
                }
            }
            "pattern" => {
                let pattern = Regex::new(rule.as_str().unwrap()).unwrap();
                if value.as_str().is_some_and(|s| !pattern.is_match(s)) {
                    return fail("not of the pattern");
                }
            }
            other => panic!("the validator does not know {other}"),
        }
    }
    Ok(())
}

fn written<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap()
}

/// `value` once for each object in it, with that object given one name more.
fn with_an_extra_name(value: &Value) -> Vec<Value> {
    let mut all = Vec::new();
    match value {
        Value::Object(members) => {
            let mut extra = value.clone();
            extra["an_extra_name"] = json!(1);
            all.push(extra);
            for (name, member) in members {
                for changed in with_an_extra_name(member) {
                    let mut copy = value.clone();
                    copy[name] = changed;
                    all.push(copy);
                }
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                for changed in with_an_extra_name(item) {
                    let mut copy = value.clone();
                    copy[index] = changed;
                    all.push(copy);
                }
            }
        }
        _ => {}
    }
    all
}

/// parameters as a client writes them, each also read back as the core reads them,
/// and refused with one name more in any of its objects. a parameter type that
/// flattens another would take that name.
fn params<P: Params + PartialEq + std::fmt::Debug>(samples: &[P]) -> Vec<Value> {
    samples
        .iter()
        .map(|sample| {
            let value = written(sample);
            assert_eq!(&decode::<P>(Some(&value)).unwrap(), sample);
            for changed in with_an_extra_name(&value) {
                let refused = decode::<P>(Some(&changed)).map_err(|error| error.reason());
                assert_eq!(refused, Err(ReasonCode::UnknownParameter), "{changed}");
            }
            value
        })
        .collect()
}

fn client() -> ClientInfo {
    ClientInfo {
        kind: "command_line".to_string(),
        name: "crewshed".to_string(),
        version: "1".to_string(),
    }
}

fn runner_ref() -> RunnerRef {
    RunnerRef {
        pool: "web".to_string(),
        slot: 1,
    }
}

fn leftover() -> Leftover {
    Leftover {
        kind: "container".to_string(),
        name: "c".to_string(),
    }
}

fn loss() -> Loss {
    Loss {
        runners: vec![runner_ref()],
        running_jobs: vec![runner_ref()],
        unknown_jobs: vec![runner_ref()],
        build: false,
        start: true,
        tokens: vec![
            Owner::Repository("o/r".to_string()),
            Owner::Organization("o".to_string()),
        ],
        evidence: vec![Evidence {
            pool: "web".to_string(),
            name: "e".to_string(),
        }],
    }
}

fn error_data() -> ErrorData {
    ErrorData {
        place: Some("params".to_string()),
        next_step: Some("Try again.".to_string()),
        preview: Some(Box::new(loss())),
        problems: Some(vec![Problem {
            path: Some("pool[0]".to_string()),
            line: Some(1),
            message: "m".to_string(),
        }]),
        problems_omitted: Some(1),
        store: Some(StoreFault {
            kind: "other".to_string(),
            code: Some(-1),
        }),
        ..ErrorData::new(ReasonCode::StoreFailed)
    }
}

fn operation() -> Operation {
    Operation {
        id: "r-1".to_string(),
        method: "runners.restart".to_string(),
        origin: client(),
        started_at: "2026-01-02T03:04:05Z".to_string(),
        finished_at: Some("2026-01-02T03:04:05Z".to_string()),
        state: OperationState::Cancelled,
        mode: Some("after_jobs".to_string()),
        deadline: Some("2026-01-02T03:04:05Z".to_string()),
        progress: Some(Progress {
            message: "m".to_string(),
        }),
        result: Some(Report {
            removed: Some(vec![leftover()]),
            failed_jobs: Some(vec![runner_ref()]),
            leftovers: Some(vec![leftover()]),
        }),
        error: Some(Box::new(error_data())),
        cancelled_by: Some(CancelledBy {
            method: "runners.stop".to_string(),
            origin: client(),
        }),
        state_revision: Some(1),
    }
}

/// an operation that has only what every one has.
fn started() -> OneOperation {
    OneOperation {
        operation: Operation {
            finished_at: None,
            state: OperationState::Running,
            mode: None,
            deadline: None,
            progress: None,
            result: None,
            error: None,
            cancelled_by: None,
            state_revision: None,
            ..operation()
        },
    }
}

fn token_entry(owner: Owner) -> TokenEntry {
    TokenEntry {
        owner,
        has_token: true,
        token_error: Some(TokenError {
            reason: ReasonCode::TokenUnreadable.into(),
            next_step: "n".to_string(),
        }),
        pools: vec!["web".to_string()],
    }
}

fn activity() -> Activity {
    Activity {
        word: "waiting".to_string(),
        since: "2026-01-02T03:04:05Z".to_string(),
        operation: Some("r-1".to_string()),
    }
}

fn runners() -> Runners {
    Runners {
        running: true,
        wanted: true,
        up: 1,
        slots: 2,
        reason: Some(StopReason {
            code: "slept".to_string(),
            message: "m".to_string(),
        }),
        restart_due: Some("2026-01-02T03:04:05Z".to_string()),
    }
}

fn pool() -> Pool {
    Pool {
        name: "web".to_string(),
        repository: Some("o/r".to_string()),
        organization: Some("o".to_string()),
        runner_group: Some("g".to_string()),
        state: "running".to_string(),
        reason: Some("r".to_string()),
        has_token: true,
        runners_up: 1,
        slots: 1,
        runners: vec![Runner {
            slot: 1,
            state: "running".to_string(),
            workload: Some("w".to_string()),
            workload_kind: Some("vm".to_string()),
            registered_name: Some("n".to_string()),
            reason: Some("r".to_string()),
            since: "2026-01-02T03:04:05Z".to_string(),
        }],
        labels: Some(vec!["l".to_string()]),
        diagnostics: Some(Diagnostics {
            limit: 1,
            written: 1,
            in_sink: Some(1),
            containers: vec![DiagnosticContainer {
                name: "c".to_string(),
                state: "retained".to_string(),
                bundle: true,
            }],
            findings: vec![DiagnosticFinding {
                container: "c".to_string(),
                export: "complete".to_string(),
                removed: false,
                kept: true,
            }],
            manual_recovery: vec!["c".to_string()],
        }),
        on_demand: Some(OnDemand {
            name: "s".to_string(),
            state: "rejected".to_string(),
            status: Some(401),
            refused_host: Some("h".to_string()),
            reason: Some("r".to_string()),
            store_error_kind: Some("other".to_string()),
            store_error_code: Some(-1),
            cleanup_incomplete: true,
            registrations: vec![PendingRegistration {
                slot: 1,
                runner_id: Some(1),
                name: "n".to_string(),
            }],
        }),
    }
}

fn configuration() -> Configuration {
    Configuration {
        path: "/c/config.toml".to_string(),
        status: "valid".to_string(),
        in_use: Some(InUse {
            source: "file".to_string(),
            read_at: "2026-01-02T03:04:05Z".to_string(),
        }),
        migration: Some(Migration {
            state: "failed".to_string(),
            at: Some("2026-01-02T03:04:05Z".to_string()),
            reason: Some("r".to_string()),
        }),
        problems: vec![Problem {
            path: None,
            line: None,
            message: "m".to_string(),
        }],
        problems_omitted: 0,
    }
}

fn state() -> State {
    State {
        state_revision: 1,
        run_id: "r".to_string(),
        core_version: "1".to_string(),
        activity: activity(),
        runners: runners(),
        configuration: configuration(),
        repositories: vec![token_entry(Owner::Repository("o/r".to_string()))],
        organizations: vec![token_entry(Owner::Organization("o".to_string()))],
        pools: vec![pool()],
        leftovers: vec![leftover()],
        removed: Some(Removed {
            at: "2026-01-02T03:04:05Z".to_string(),
            items: vec![leftover()],
        }),
        operations: vec![operation()],
    }
}

fn update(content: Content) -> Value {
    written(&Update {
        subscription: "s".to_string(),
        topic: "state".to_string(),
        state_revision: 2,
        content,
    })
}

/// each method's parameters and results.
fn samples() -> BTreeMap<&'static str, (Vec<Value>, Vec<Value>)> {
    let none = || params(&[NoParams {}]);
    let empty = || vec![written(&Empty {})];
    let stop = || {
        params(&[
            StopParams::default(),
            StopParams {
                mode: StopMode::AfterJobs,
                wait_limit_seconds: NonZeroU64::new(1),
                preview: true,
                accept: Accept::Loss(loss()),
                request_key: Some("k".to_string()),
            },
            StopParams {
                mode: StopMode::IfIdle,
                accept: Accept::MaxFailedJobs(0),
                ..StopParams::default()
            },
            StopParams {
                accept: Accept::Any,
                ..StopParams::default()
            },
        ])
    };
    let operation_id = || {
        params(&[OperationParams {
            operation: "r-1".to_string(),
        }])
    };
    let one = || vec![written(&started())];
    let finished = || {
        vec![written(&OneOperation {
            operation: operation(),
        })]
    };
    let destructive = || {
        vec![
            written(&OrPreview::<OneOperation>::Preview { preview: loss() }),
            written(&OrPreview::Done(started())),
        ]
    };
    let states = || vec![written(&state())];
    let status = CoreStatus {
        state_revision: 1,
        core_version: "1".to_string(),
        run_id: "r".to_string(),
        activity: activity(),
        runners: runners(),
        build_running: false,
        held_evidence: 0,
        leftovers: vec![leftover()],
        operations: vec![operation()],
    };
    let hello = Hello {
        version: 3,
        core_version: "1".to_string(),
        run_id: "r".to_string(),
        methods: vec!["core.ping".to_string()],
        topics: vec!["state".to_string()],
    };
    let changed = TokenChanged {
        owner: Owner::Repository("o/r".to_string()),
        state_revision: 1,
    };
    BTreeMap::from([
        (
            "core.hello",
            (
                params(&[HelloParams {
                    versions: vec![3],
                    client: client(),
                }]),
                vec![written(&hello)],
            ),
        ),
        ("core.ping", (none(), empty())),
        ("core.status", (none(), vec![written(&status)])),
        ("core.describe", (none(), vec![written(&describe())])),
        ("core.stop", (stop(), destructive())),
        ("state.get", (none(), states())),
        (
            "state.wait",
            (params(&[StateWaitParams { state_revision: 1 }]), states()),
        ),
        (
            "events.subscribe",
            (
                params(&[SubscribeParams {
                    topic: Topic::State,
                }]),
                vec![written(&Subscribed {
                    subscription: "s".to_string(),
                })],
            ),
        ),
        (
            "events.unsubscribe",
            (
                params(&[UnsubscribeParams {
                    subscription: "s".to_string(),
                }]),
                empty(),
            ),
        ),
        (
            "operations.list",
            (
                none(),
                vec![written(&Operations {
                    operations: vec![operation()],
                })],
            ),
        ),
        ("operations.get", (operation_id(), finished())),
        ("operations.wait", (operation_id(), finished())),
        (
            "operations.cancel",
            (
                params(&[
                    CancelParams {
                        operation: "r-1".to_string(),
                        ..CancelParams::default()
                    },
                    CancelParams {
                        operation: "r-1".to_string(),
                        preview: true,
                        accept: Accept::Any,
                    },
                    CancelParams {
                        operation: "r-1".to_string(),
                        preview: false,
                        accept: Accept::Loss(loss()),
                    },
                ]),
                destructive(),
            ),
        ),
        (
            "runners.start",
            (
                [
                    params(&[
                        StartParams::default(),
                        StartParams {
                            form: StartForm::Plain,
                            request_key: Some("k".to_string()),
                        },
                    ]),
                    // a client can also write the word that is the default.
                    vec![json!({"form": "plain"})],
                ]
                .concat(),
                one(),
            ),
        ),
        ("runners.stop", (stop(), destructive())),
        ("runners.restart", (stop(), destructive())),
        (
            "tokens.list",
            (
                none(),
                vec![written(&Tokens {
                    tokens: vec![
                        token_entry(Owner::Repository("o/r".to_string())),
                        token_entry(Owner::Organization("o".to_string())),
                    ],
                })],
            ),
        ),
        (
            "tokens.set",
            (
                params(&[
                    SetTokenParams {
                        owner: Owner::Repository("o/r".to_string()),
                        token: Token::new("t".to_string()),
                    },
                    SetTokenParams {
                        owner: Owner::Organization("o".to_string()),
                        token: Token::new("t".to_string()),
                    },
                ]),
                vec![written(&changed)],
            ),
        ),
        (
            "tokens.remove",
            (
                params(&[
                    RemoveTokenParams {
                        owner: Owner::Organization("o".to_string()),
                        preview: false,
                        accept: Accept::Nothing,
                    },
                    RemoveTokenParams {
                        owner: Owner::Repository("o/r".to_string()),
                        preview: true,
                        accept: Accept::Loss(loss()),
                    },
                    RemoveTokenParams {
                        owner: Owner::Organization("o".to_string()),
                        preview: false,
                        accept: Accept::Any,
                    },
                ]),
                vec![
                    written(&OrPreview::<TokenChanged>::Preview { preview: loss() }),
                    written(&OrPreview::Done(changed.clone())),
                ],
            ),
        ),
    ])
}

#[test]
fn the_catalogue_lists_exactly_the_methods_and_topics() {
    let description = describe();
    let methods: Vec<&str> = description
        .methods
        .iter()
        .map(|method| method.name.as_str())
        .collect();
    assert_eq!(
        methods,
        [
            "core.hello",
            "core.ping",
            "core.status",
            "core.describe",
            "core.stop",
            "state.get",
            "state.wait",
            "events.subscribe",
            "events.unsubscribe",
            "operations.list",
            "operations.get",
            "operations.wait",
            "operations.cancel",
            "runners.start",
            "runners.stop",
            "runners.restart",
            "tokens.list",
            "tokens.set",
            "tokens.remove",
        ]
    );
    let topics: Vec<&str> = description
        .topics
        .iter()
        .map(|topic| topic.name.as_str())
        .collect();
    assert_eq!(topics, ["state"]);
    let read: Description = serde_json::from_value(written(&description)).unwrap();
    assert_eq!(read, description);
}

#[test]
fn each_methods_schemas_agree_with_what_is_written() {
    let samples = samples();
    let description = describe();
    assert_eq!(samples.len(), description.methods.len());
    for method in &description.methods {
        let (params, results) = &samples[method.name.as_str()];
        for (schema, values) in [(&method.params, params), (&method.result, results)] {
            for value in values {
                if let Err(why) = wrong(schema, schema, value) {
                    panic!("{}: {why}", method.name);
                }
            }
        }
        // the core refuses a name it does not know, and the schema says so.
        let mut extra = params[0].clone();
        extra["later"] = json!(1);
        assert!(
            wrong(&method.params, &method.params, &extra).is_err(),
            "{}",
            method.name
        );
        assert_eq!(
            method.params["additionalProperties"], false,
            "{}",
            method.name
        );
        // a result can gain fields within the version.
        assert!(
            method.result.get("additionalProperties").is_none(),
            "{}",
            method.name
        );
    }
}

/// every schema of an integer within `schema`.
fn integers<'a>(schema: &'a Value, found: &mut Vec<&'a Value>) {
    match schema {
        Value::Object(rules) => {
            let is = |name: &Value| name == "integer";
            if rules.get("type").is_some_and(|names| {
                is(names) || names.as_array().is_some_and(|names| names.iter().any(is))
            }) {
                found.push(schema);
            }
            // `if` is a condition on a value and not the value's schema.
            for (keyword, rule) in rules {
                if keyword != "if" {
                    integers(rule, found);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                integers(item, found);
            }
        }
        _ => {}
    }
}

/// the schema of the method's parameters takes exactly what decoding them takes.
fn agree<P: Params + std::fmt::Debug>(method: &str, cases: &[(Value, bool)]) {
    let description = describe();
    let schema = &description
        .methods
        .iter()
        .find(|listed| listed.name == method)
        .unwrap()
        .params;
    for (params, taken) in cases {
        let by_schema = wrong(schema, schema, params);
        assert_eq!(
            by_schema.is_ok(),
            *taken,
            "{method} {params}: {by_schema:?}"
        );
        let decoded = decode::<P>(Some(params));
        assert_eq!(decoded.is_ok(), *taken, "{method} {params}: {decoded:?}");
    }
}

/// how many schemas of an object `schema` holds, each of which takes no property that
/// it does not declare.
fn closed_objects(method: &str, schema: &Value) -> usize {
    let inner: usize = match schema {
        Value::Object(rules) => rules.values().map(|v| closed_objects(method, v)).sum(),
        Value::Array(items) => items.iter().map(|v| closed_objects(method, v)).sum(),
        _ => 0,
    };
    if schema.get("type") != Some(&json!("object")) {
        return inner;
    }
    assert_eq!(
        schema.get("additionalProperties"),
        Some(&json!(false)),
        "{method}: {schema}"
    );
    inner + 1
}

#[test]
fn every_object_in_a_parameter_schema_is_closed() {
    let description = describe();
    for method in &description.methods {
        let params = serde_json::to_value(&method.params).unwrap();
        let least = if method.name == "core.hello" { 2 } else { 1 };
        assert!(
            closed_objects(&method.name, &params) >= least,
            "{}",
            method.name
        );
    }
}

#[test]
fn the_parameter_schemas_take_what_decoding_takes() {
    let most = u64::from(u32::MAX);
    for method in ["core.stop", "runners.stop", "runners.restart"] {
        agree::<StopParams>(
            method,
            &[
                (json!({}), true),
                (json!({"mode": "after_jobs"}), true),
                (json!({"request_key": "é".repeat(200)}), true),
                (json!({"request_key": "a".repeat(201)}), false),
                (json!({"accept": {"loss": {"later": 1}}}), false),
                (json!({"mode": "after_jobs", "wait_limit_seconds": 1}), true),
                (json!({"wait_limit_seconds": null}), true),
                (json!({"mode": "now", "wait_limit_seconds": null}), true),
                (json!({"wait_limit_seconds": 1}), false),
                (json!({"mode": "now", "wait_limit_seconds": 1}), false),
                (json!({"mode": "if_idle", "wait_limit_seconds": 1}), false),
                (json!({"accept": {"max_failed_jobs": most}}), true),
                (json!({"accept": {"max_failed_jobs": most + 1}}), false),
                (
                    json!({"accept": {"loss": {"runners": [{"pool": "a", "slot": most + 1}]}}}),
                    false,
                ),
            ],
        );
    }
    agree::<StartParams>(
        "runners.start",
        &[
            (json!({"request_key": "é".repeat(200)}), true),
            (json!({"request_key": "a".repeat(201)}), false),
        ],
    );
    agree::<HelloParams>(
        "core.hello",
        &[
            (json!({"versions": [most], "client": client()}), true),
            (json!({"versions": [most + 1], "client": client()}), false),
        ],
    );
    let past_u64: Value = serde_json::from_str("18446744073709551616").unwrap();
    agree::<StateWaitParams>(
        "state.wait",
        &[
            (json!({"state_revision": u64::MAX}), true),
            (json!({"state_revision": past_u64}), false),
        ],
    );
    agree::<CancelParams>(
        "operations.cancel",
        &[(
            json!({"operation": "r", "accept": {"max_failed_jobs": most + 1}}),
            false,
        )],
    );
    // later integers too: none is without the range of its type.
    for method in describe().methods {
        let mut found = Vec::new();
        integers(&method.params, &mut found);
        for schema in found {
            assert!(schema.get("maximum").is_some(), "{}: {schema}", method.name);
        }
    }
}

#[test]
fn the_topics_schema_agrees_with_what_is_written() {
    let schema = &describe().topics[0].update;
    let snapshot = update(Content::Snapshot {
        snapshot: Box::new(state()),
    });
    let changes = |changed: Changes| {
        update(Content::Changes {
            previous_state_revision: 1,
            changed: Box::new(changed),
            removed: Removals {
                pools: vec!["a".to_string()],
                operations: vec!["b".to_string()],
                repositories: vec!["o/r".to_string()],
                organizations: vec!["o".to_string()],
            },
        })
    };
    let whole = state();
    let all = changes(Changes {
        state_revision: Some(2),
        run_id: Some(whole.run_id),
        core_version: Some(whole.core_version),
        activity: Some(whole.activity),
        runners: Some(whole.runners),
        configuration: Some(whole.configuration),
        repositories: whole.repositories,
        organizations: whole.organizations,
        pools: whole.pools,
        leftovers: Some(whole.leftovers),
        removed: whole.removed,
        operations: whole.operations,
    });
    for value in [snapshot, all, changes(Changes::default())] {
        if let Err(why) = wrong(schema, schema, &value) {
            panic!("{why}");
        }
    }
    // `changed` has the fields of the state.
    let fields = |name: &str| -> Vec<&String> {
        schema["$defs"][name]["properties"]
            .as_object()
            .unwrap()
            .keys()
            .collect()
    };
    assert_eq!(fields("Changes"), fields("State"));
}

#[test]
fn the_errors_list_every_reason_code_and_their_data_agrees_with_its_schema() {
    let errors = describe().errors;
    let mut bare = written(&ErrorData::new(ReasonCode::CoreFault));
    for value in [written(&error_data()), bare.clone()] {
        wrong(&errors.data, &errors.data, &value).unwrap();
    }
    // `place` is always there, null or not.
    bare.as_object_mut().unwrap().remove("place");
    assert!(wrong(&errors.data, &errors.data, &bare).is_err());

    let listed: Vec<Value> = errors
        .reasons
        .iter()
        .map(|reason| written(&reason.reason))
        .collect();
    assert_eq!(listed.len(), ReasonCode::ALL.len());
    assert_eq!(
        Value::Array(listed),
        errors.data["$defs"]["ReasonCode"]["enum"]
    );
}

/// the table of the protocol page, for the codes this part has.
#[test]
fn each_reason_code_has_the_category_and_retry_of_the_protocol_page() {
    let page = include_str!("../../../docs/core/protocol-v3.md");
    for &code in ReasonCode::ALL {
        let word = |value: &Value| format!("`{}`", value.as_str().unwrap());
        let (reason, category, retry) = (
            word(&written(&code)),
            word(&written(&code.category())),
            word(&written(&code.retry())),
        );
        // the page names one stop reason of an event and says "such as".
        if matches!(code, ReasonCode::NetworkChanged | ReasonCode::RestartLimit) {
            continue;
        }
        let listed = page.lines().any(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            match cells.as_slice() {
                // the table of the core's codes.
                [_, first, second, reasons, _] => {
                    *first == category && *second == retry && reasons.contains(&reason)
                }
                // the table of the client library's codes.
                [_, _, first, second, third, _] => {
                    *first == category && *second == retry && *third == reason
                }
                _ => false,
            }
        });
        assert!(listed, "{reason} {category} {retry}");
    }
}

#[test]
fn only_the_token_of_tokens_set_is_write_only() {
    let description = describe();
    let mut write_only = Vec::new();
    for method in &description.methods {
        for (side, schema) in [("params", &method.params), ("result", &method.result)] {
            // a schema that describes itself holds no schema's keywords as values.
            if schema.to_string().contains("\"writeOnly\":true") {
                write_only.push((method.name.as_str(), side));
            }
        }
    }
    assert_eq!(write_only, [("tokens.set", "params")]);
    let set = &description
        .methods
        .iter()
        .find(|method| method.name == "tokens.set")
        .unwrap()
        .params;
    assert_eq!(set["properties"]["token"]["$ref"], "#/$defs/Token");
    assert_eq!(set["$defs"]["Token"]["writeOnly"], true);
    assert_eq!(set["$defs"]["Token"]["type"], "string");
    // the schema takes one name and refuses both and neither, as the core does,
    // which takes a `null` name as left out.
    for (params, taken) in [
        (json!({"token": "t"}), false),
        (
            json!({"repository": "o/r", "organization": "o", "token": "t"}),
            false,
        ),
        (json!({"repository": null, "token": "t"}), false),
        (json!({"repository": "o/r", "token": "t"}), true),
        (
            json!({"repository": "o/r", "organization": null, "token": "t"}),
            true,
        ),
        (
            json!({"repository": null, "organization": "o", "token": "t"}),
            true,
        ),
    ] {
        assert_eq!(wrong(set, set, &params).is_ok(), taken, "{params}");
        assert_eq!(
            decode::<SetTokenParams>(Some(&params)).is_ok(),
            taken,
            "{params}"
        );
    }
}

/// decodes a method's parameters as the core does, and gives them as they were taken.
fn read(method: &str, params: &Value) -> Result<Value, ParamError> {
    fn to<P: Params>(params: &Value) -> Result<Value, ParamError> {
        decode::<P>(Some(params)).map(|read| written(&read))
    }
    match method {
        "core.hello" => to::<HelloParams>(params),
        "core.ping" | "core.status" | "core.describe" | "state.get" | "operations.list"
        | "tokens.list" => to::<NoParams>(params),
        "core.stop" | "runners.stop" | "runners.restart" => to::<StopParams>(params),
        "state.wait" => to::<StateWaitParams>(params),
        "events.subscribe" => to::<SubscribeParams>(params),
        "events.unsubscribe" => to::<UnsubscribeParams>(params),
        "operations.get" | "operations.wait" => to::<OperationParams>(params),
        "operations.cancel" => to::<CancelParams>(params),
        "runners.start" => to::<StartParams>(params),
        "tokens.set" => to::<SetTokenParams>(params),
        "tokens.remove" => to::<RemoveTokenParams>(params),
        other => panic!("no parameter type is known for {other}"),
    }
}

/// text that must appear in nothing a refusal holds.
const PLANTED: &str = "Planted";

/// the values that one field takes and refuses, in parameters of one method that
/// hold the field.
struct Field {
    method: &'static str,
    params: Value,
    place: &'static str,
    accepted: Vec<String>,
    refused: Vec<String>,
}

fn owned(values: &[&str]) -> Vec<String> {
    values.iter().map(ToString::to_string).collect()
}

/// each field of the page's table but the token, at both ends of its length, past
/// them, and against each rule of its characters.
fn fields() -> Vec<Field> {
    let a = |times: usize| "a".repeat(times);
    let e = |times: usize| "é".repeat(times);
    let field = |method, params, place, accepted: Vec<String>, mut refused: Vec<String>| {
        // past every greatest length, and with text that no refusal may repeat.
        refused.push(PLANTED.repeat(30));
        Field {
            method,
            params,
            place,
            accepted,
            refused,
        }
    };
    let hello = json!({
        "versions": [3],
        "client": {"kind": "gui", "name": "g", "version": "1"}
    });
    let repository = format!("{}/{}", a(100), "b".repeat(100));
    let mut all = vec![
        field(
            "core.hello",
            hello.clone(),
            "params.client.kind",
            vec!["a".into(), a(32), "command_line".into(), "a0_".into()],
            {
                let mut refused = owned(&[
                    "", "Planted", "aPlanted", "1a", "_a", "a-b", "a b", "a\n", "é",
                ]);
                refused.push(a(33));
                refused
            },
        ),
        field(
            "core.hello",
            hello.clone(),
            "params.client.name",
            vec![" ".into(), " ~!\"\\".into(), a(64)],
            vec![
                String::new(),
                a(65),
                "Planted\t".into(),
                "Planted\n".into(),
                "Planted\u{7f}".into(),
                "Planté".into(),
            ],
        ),
        field(
            "core.hello",
            hello,
            "params.client.version",
            vec!["!".into(), format!("1.2.3+{}", a(40)), "~".repeat(64)],
            vec![
                String::new(),
                a(65),
                "Planted 1".into(),
                "Planted\n".into(),
                "Planted\u{7f}".into(),
                "Planté".into(),
            ],
        ),
        field(
            "runners.start",
            json!({"request_key": "k"}),
            "params.request_key",
            vec!["k".into(), "\n".into(), e(200)],
            vec![String::new(), e(201)],
        ),
        field(
            "core.stop",
            json!({"request_key": "k"}),
            "params.request_key",
            vec!["k".into(), e(200)],
            vec![String::new(), e(201)],
        ),
        field(
            "events.unsubscribe",
            json!({"subscription": "s"}),
            "params.subscription",
            vec!["s".into(), e(64)],
            vec![String::new(), e(65)],
        ),
        field(
            "tokens.set",
            json!({"organization": "o", "token": "t"}),
            "params.organization",
            vec!["o".into(), "0".into(), "A-b-".into(), a(100)],
            {
                let mut refused = owned(&["", "-a", "a_b", "a.b", "a/b", "a\n", "é"]);
                refused.push(a(101));
                refused
            },
        ),
        field(
            "tokens.remove",
            json!({"repository": "o/r"}),
            "params.repository",
            {
                let mut accepted = owned(&[
                    "o/r", "0-/_", "o/.a", "o/..a", "o/...", "o/a..", "o/-", "o/.-",
                ]);
                accepted.push(repository.clone());
                accepted.push(format!("o/.{}", a(99)));
                accepted.push(format!("o/..{}", a(98)));
                accepted
            },
            {
                let mut refused = owned(&[
                    "", "ab", "abc", "o/", "/rr", "-o/r", "o_/r", "o./r", "o/.", "o/..", "o/r/s",
                    "o/r\n", "o/é", "o/a b",
                ]);
                // each part past its own length, within that of the whole.
                refused.push(format!("{}/r", a(101)));
                refused.push(format!("o/{}", a(101)));
                refused.push(format!("o/.{}", a(100)));
                refused.push(format!("o/..{}", a(99)));
                refused.push(format!("{repository}b"));
                refused
            },
        ),
    ];
    for method in ["operations.get", "operations.wait", "operations.cancel"] {
        all.push(field(
            method,
            json!({"operation": "r"}),
            "params.operation",
            vec!["r".into(), e(64)],
            vec![String::new(), e(65)],
        ));
    }
    // the names within an accepted loss.
    let runner = || json!([{"pool": "p", "slot": 1}]);
    let evidence = json!({"accept": {"loss": {"evidence": [{"pool": "p", "name": "n"}]}}});
    for (params, place, most) in [
        (
            json!({"accept": {"loss": {"runners": runner()}}}),
            "params.accept.loss.runners[0].pool",
            64,
        ),
        (
            json!({"accept": {"loss": {"running_jobs": runner()}}}),
            "params.accept.loss.running_jobs[0].pool",
            64,
        ),
        (
            json!({"accept": {"loss": {"unknown_jobs": runner()}}}),
            "params.accept.loss.unknown_jobs[0].pool",
            64,
        ),
        (evidence.clone(), "params.accept.loss.evidence[0].pool", 64),
        (evidence, "params.accept.loss.evidence[0].name", 200),
    ] {
        all.push(field(
            "core.stop",
            params,
            place,
            vec!["p".into(), "\n".into(), e(most)],
            vec![String::new(), e(most + 1)],
        ));
    }
    all.push(field(
        "operations.cancel",
        json!({"operation": "r", "accept": {"loss": {"tokens": [{"organization": "o"}]}}}),
        "params.accept.loss.tokens[0].organization",
        vec![a(100)],
        vec![String::new(), a(101), "-a".into()],
    ));
    all.push(field(
        "runners.stop",
        json!({"accept": {"loss": {"tokens": [{"repository": "o/r"}]}}}),
        "params.accept.loss.tokens[0].repository",
        vec![repository],
        vec!["o/..".into(), format!("o/{}", a(101))],
    ));
    all
}

/// the JSON pointer of a place, such as `params.accept.loss.runners[0].pool`.
fn pointer(place: &str) -> String {
    place
        .trim_start_matches("params")
        .replace('[', ".")
        .replace(']', "")
        .replace('.', "/")
}

#[test]
fn each_text_field_takes_what_its_limit_says_in_the_schema_and_the_check() {
    let description = describe();
    for Field {
        method,
        params,
        place,
        accepted,
        refused,
    } in fields()
    {
        let schema = &description
            .methods
            .iter()
            .find(|listed| listed.name == method)
            .unwrap()
            .params;
        let with = |text: &str| {
            let mut params = params.clone();
            *params.pointer_mut(&pointer(place)).unwrap() = json!(text);
            params
        };
        for text in &accepted {
            let params = with(text);
            if let Err(why) = wrong(schema, schema, &params) {
                panic!("{method} {place} {text:?}: {why}");
            }
            // taken as it was sent.
            let taken = read(method, &params).unwrap_or_else(|error| panic!("{text:?}: {error}"));
            assert_eq!(taken.pointer(&pointer(place)), Some(&json!(text)));
        }
        for text in &refused {
            let params = with(text);
            assert!(
                wrong(schema, schema, &params).is_err(),
                "{method} {place} {text:?}"
            );
            let error = read(method, &params).expect_err(text);
            assert_eq!(error.place(), place, "{method} {text:?}");
            assert_eq!(error.reason(), ReasonCode::InvalidParameter, "{text:?}");
            assert_eq!(error.category(), Category::InvalidInput);
            for form in [format!("{error}"), format!("{error:#?}")] {
                assert!(!form.contains(PLANTED), "{form}");
            }
        }
    }
    // a field that can be left out can be `null`.
    for (method, params) in [
        ("runners.start", json!({"request_key": null})),
        ("core.stop", json!({"request_key": null})),
        (
            "tokens.remove",
            json!({"repository": "o/r", "organization": null}),
        ),
    ] {
        let schema = &description
            .methods
            .iter()
            .find(|listed| listed.name == method)
            .unwrap()
            .params;
        wrong(schema, schema, &params).unwrap();
        read(method, &params).unwrap();
    }
}

/// a row of the page's table of text fields.
struct Row {
    sent_in: String,
    min: u64,
    max: u64,
}

/// the page's table of text fields, by the name of the field.
fn page_rows() -> BTreeMap<String, Row> {
    let page = include_str!("../../../docs/core/protocol-v3.md");
    let cells = |line: &str| -> Vec<String> {
        line.split('|')
            .map(|cell| cell.trim().to_string())
            .collect()
    };
    let number = |text: &str| -> u64 {
        let digits: String = text
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == ',')
            .filter(char::is_ascii_digit)
            .collect();
        digits.parse().unwrap()
    };
    page.lines()
        .skip_while(|line| cells(line) != ["", "Field", "Sent in", "Length", "Characters", ""])
        .skip(2)
        .take_while(|line| line.starts_with('|'))
        .map(|line| {
            let cells = cells(line);
            let (min, max) = cells[3].split_once(" to ").unwrap();
            let field = cells[1].split('`').nth(1).unwrap().to_string();
            let row = Row {
                sent_in: cells[2].clone(),
                min: number(min),
                max: number(max),
            };
            (field, row)
        })
        .collect()
}

/// fails on a keyword that the walk does not know, which could admit a text that it
/// would not find.
fn known(rules: &serde_json::Map<String, Value>, place: &str) {
    for keyword in rules.keys() {
        assert!(
            [
                "$schema",
                "$defs",
                "$ref",
                "title",
                "description",
                "format",
                "default",
                "writeOnly",
                "if",
                "then",
                "type",
                "properties",
                "required",
                "additionalProperties",
                "items",
                "enum",
                "const",
                "oneOf",
                "anyOf",
                "minimum",
                "maximum",
                "minLength",
                "maxLength",
                "pattern",
            ]
            .contains(&keyword.as_str()),
            "{place}: the walk does not know {keyword}"
        );
    }
}

/// the schema that a reference names.
fn referenced<'a>(root: &'a Value, name: &Value) -> &'a Value {
    let name = name.as_str().unwrap().strip_prefix("#/$defs/").unwrap();
    &root["$defs"][name]
}

/// `schema`, its branches and what they reference, at any depth: each can name what
/// an object holds.
fn parts<'a>(root: &'a Value, schema: &'a Value, all: &mut Vec<&'a Value>) {
    all.push(schema);
    if let Some(name) = schema.get("$ref") {
        parts(root, referenced(root, name), all);
    }
    for keyword in ["oneOf", "anyOf"] {
        for branch in schema[keyword].as_array().into_iter().flatten() {
            parts(root, branch, all);
        }
    }
}

/// what a reference and the keywords beside it say together: both hold. it fails
/// where one would hide a place of the other.
fn joined(root: &Value, rules: &serde_json::Map<String, Value>, place: &str) -> Value {
    let mut joined = referenced(root, &rules["$ref"]).clone();
    let join = |own: &mut Value, rule: &Value, what: &str| {
        assert!(
            own.is_null() || own == rule,
            "{place}: the walk cannot join two of {what}"
        );
        *own = rule.clone();
    };
    for (keyword, rule) in rules {
        match keyword.as_str() {
            "$ref" => {}
            "properties" => {
                for (name, rule) in rule.as_object().unwrap() {
                    join(&mut joined[keyword][name], rule, name);
                }
            }
            "type" | "items" | "additionalProperties" | "oneOf" | "anyOf" | "enum" | "const" => {
                join(&mut joined[keyword], rule, keyword);
            }
            // such as a limit, which holds with what is referenced.
            _ => joined[keyword] = rule.clone(),
        }
    }
    joined
}

/// every place within `schema` that can hold a text, with what the schema says of it
/// there.
fn text_places(root: &Value, schema: &Value, place: &str, found: &mut Vec<(String, Value)>) {
    let Some(rules) = schema.as_object() else {
        if schema == &Value::Bool(true) {
            found.push((place.to_string(), json!({})));
        }
        return;
    };
    known(rules, place);
    if rules.contains_key("$ref") {
        text_places(root, &joined(root, rules, place), place, found);
        return;
    }
    if let Some(words) = rules.get("const").or_else(|| rules.get("enum")) {
        let text = |word: &Value| word.is_string();
        if text(words) || words.as_array().is_some_and(|words| words.iter().any(text)) {
            found.push((place.to_string(), schema.clone()));
        }
        return;
    }
    let types: Option<Vec<&str>> = rules.get("type").map(|names| match names {
        Value::Array(names) => names.iter().filter_map(Value::as_str).collect(),
        name => vec![name.as_str().unwrap()],
    });
    let branches: Vec<&Value> = ["oneOf", "anyOf"]
        .iter()
        .filter_map(|keyword| rules.get(*keyword)?.as_array())
        .flatten()
        .collect();
    // where nothing beside them holds a value, each branch is a form that it can have.
    let holds = ["properties", "additionalProperties", "items"];
    if types.is_none() && !branches.is_empty() && !holds.iter().any(|k| rules.contains_key(*k)) {
        for branch in branches {
            text_places(root, branch, place, found);
        }
        return;
    }
    let may_be = |name: &str| types.as_ref().is_none_or(|types| types.contains(&name));
    if may_be("string") {
        found.push((place.to_string(), schema.clone()));
    }
    if may_be("object") {
        let own = rules.get("properties").and_then(Value::as_object);
        // beside a type, a branch narrows what `properties` declares, and can declare
        // a name of its own, itself or through a reference or a further branch.
        let mut all = Vec::new();
        parts(root, schema, &mut all);
        let within = &all[1..];
        for part in within.iter().filter_map(|part| part.as_object()) {
            known(part, place);
        }
        let in_branches = within
            .iter()
            .filter_map(|part| part.get("properties")?.as_object())
            .flatten()
            .filter(|(name, _)| own.is_none_or(|own| !own.contains_key(*name)));
        for (name, rule) in own.into_iter().flatten().chain(in_branches) {
            text_places(root, rule, &format!("{place}.{name}"), found);
        }
        // a name that the schema does not list is a text of its own, and what it
        // holds is as the schema says.
        let unlisted = rules.get("additionalProperties");
        let others = std::iter::once(unlisted.unwrap_or(&Value::Bool(true))).chain(
            within
                .iter()
                .filter_map(|part| part.get("additionalProperties")),
        );
        for values in others.filter(|values| *values != &Value::Bool(false)) {
            let place = format!("{place}.*");
            found.push((place.clone(), json!({})));
            text_places(root, values, &place, found);
        }
    }
    if may_be("array") {
        let items = rules.get("items").unwrap_or(&Value::Bool(true));
        text_places(root, items, &format!("{place}[]"), found);
    }
}

/// the first text that `value` holds at `place`, where `[]` stands for any position
/// of a list, with the place that names it.
fn text_at(value: &Value, place: &str) -> Option<(String, String)> {
    let Some((list, rest)) = place.split_once("[]") else {
        let text = value.pointer(&pointer(place))?.as_str()?;
        return Some((place.to_string(), text.to_string()));
    };
    let items = value.pointer(&pointer(list))?.as_array()?.len();
    (0..items).find_map(|item| text_at(value, &format!("{list}[{item}]{rest}")))
}

/// adds two copies of the item of each list on the way to `at` to the end of its
/// list, and gives the place of the text within the first copies, which are neither
/// the first item nor the last: a check that reads only one of those does not see it.
fn in_a_middle_item(params: &mut Value, at: &str) -> String {
    let mut further = String::new();
    let mut rest = at;
    while let Some((list, after)) = rest.split_once('[') {
        let (item, after) = after.split_once(']').unwrap();
        further.push_str(list);
        let items = params.pointer_mut(&pointer(&further)).unwrap();
        let items = items.as_array_mut().unwrap();
        let copy = items[item.parse::<usize>().unwrap()].clone();
        items.push(copy.clone());
        items.push(copy);
        further = format!("{further}[{}]", items.len() - 2);
        rest = after;
    }
    further + rest
}

/// the fields whose limit JSON Schema cannot express, each with a test of its own.
const EXCEPTIONS: [(&str, &str); 1] = [("tokens.set", "params.token")];

/// guards the parameters that are added later.
#[test]
fn every_text_of_a_parameter_has_a_limit_that_the_check_and_the_page_share() {
    let samples = samples();
    let rows = page_rows();
    let mut excepted = Vec::new();
    for method in describe().methods {
        let name = method.name.as_str();
        let mut places = Vec::new();
        text_places(&method.params, &method.params, "params", &mut places);
        for (place, schema) in places {
            if EXCEPTIONS.contains(&(name, place.as_str())) {
                excepted.push((name.to_string(), place));
                continue;
            }
            let refusal = |params: &Value| {
                let refused = read(name, params).err();
                refused.map(|error| (error.reason(), error.place().to_string()))
            };
            // an accepted value with a text at the place, in a list in a middle item.
            let tried = || {
                let (mut params, at, text) = samples[name]
                    .0
                    .iter()
                    .find_map(|sample| {
                        let (at, text) = text_at(sample, &place)?;
                        Some((sample.clone(), at, text))
                    })
                    .unwrap_or_else(|| panic!("{name}: no accepted value to try for {place}"));
                let at = in_a_middle_item(&mut params, &at);
                // accepted as it is, so a refusal is of what is then put at the place.
                assert_eq!(
                    refusal(&params),
                    None,
                    "{name}: the value to try for {place}"
                );
                (params, at, text)
            };

            if schema.get("const").or_else(|| schema.get("enum")).is_some() {
                let (mut params, at, _) = tried();
                *params.pointer_mut(&pointer(&at)).unwrap() = json!("another_word");
                let expected = Some((ReasonCode::UnknownWord, at));
                assert_eq!(refusal(&params), expected, "{name}: the words of {place}");
                continue;
            }

            let most = schema["maxLength"].as_u64().unwrap_or_else(|| {
                panic!("{name}: {place} has neither a greatest length nor fixed words")
            });
            let least = schema["minLength"].as_u64().unwrap_or(0);
            let (params, at, text) = tried();
            // without a pattern, two bytes each, so that a check that counts bytes fails.
            let (start, filler) = match schema.get("pattern") {
                Some(_) => (text.as_str(), text.chars().last().unwrap_or('a')),
                None => ("", 'é'),
            };
            let refusal_of_length = |length: u64| {
                let length = usize::try_from(length).unwrap();
                let filled: String = start
                    .chars()
                    .chain(std::iter::repeat(filler))
                    .take(length)
                    .collect();
                let mut params = params.clone();
                *params.pointer_mut(&pointer(&at)).unwrap() = json!(filled);
                refusal(&params)
            };
            let refused = Some((ReasonCode::InvalidParameter, at.clone()));
            let longer = refusal_of_length(most + 1);
            assert_eq!(longer, refused, "{name}: {place} past its greatest length");
            if let Some(short) = least.checked_sub(1) {
                let shorter = refusal_of_length(short);
                assert_eq!(shorter, refused, "{name}: {place} under its least length");
            }
            // a repository is an owner and a name of at most 100 characters each, which
            // repeating one character cannot fill. the per-field test sends a full one.
            if !place.ends_with(".repository") {
                let longest = refusal_of_length(most);
                assert_eq!(longest, None, "{name}: {place} at its greatest length");
            }

            let (field, list) = match place.strip_prefix("params.accept.loss.") {
                Some(inner) => (inner.rsplit('.').next().unwrap(), inner.split('[').next()),
                None => (place.strip_prefix("params.").unwrap(), None),
            };
            let row = rows
                .get(field)
                .unwrap_or_else(|| panic!("{name}: the page has no row for {place}"));
            let sent_in = if row.sent_in == "As `organization`" {
                &rows["organization"].sent_in
            } else {
                &row.sent_in
            };
            let named = match list {
                Some(list) => {
                    sent_in.contains("`accept.loss`") && sent_in.contains(&format!("`{list}`"))
                }
                None => {
                    sent_in.contains(&format!("`{name}`"))
                        || sent_in == "Each method that starts an operation"
                }
            };
            assert!(named, "{name}: the row of {field} does not cover {place}");
            assert_eq!((row.min, row.max), (least, most), "{name}: {place}");
        }
    }
    let exceptions: Vec<(String, String)> = EXCEPTIONS
        .map(|(method, place)| (method.to_string(), place.to_string()))
        .to_vec();
    assert_eq!(excepted, exceptions);
    // the `id` is not a parameter, so no schema holds its limit.
    assert_eq!((rows["id"].min, rows["id"].max), (0, MAX_ID_CHARS as u64));
}

/// the exception: JSON Schema counts neither UTF-16 code units nor a trimmed text.
#[test]
fn the_token_gives_its_limit_in_words_and_in_the_check() {
    let description = describe();
    let set = &description
        .methods
        .iter()
        .find(|method| method.name == "tokens.set")
        .unwrap()
        .params;
    let words = set["$defs"]["Token"]["description"].as_str().unwrap();
    assert!(
        words
            .replace('\n', " ")
            .contains("1 to 1,280 UTF-16 code units"),
        "{words}"
    );
    let row = &page_rows()["token"];
    assert_eq!((row.min, row.max), (1, 1280));
    let set = |token: &str| read("tokens.set", &json!({"organization": "o", "token": token}));
    for token in [
        "t".to_string(),
        "a".repeat(1280),
        "é".repeat(1280),
        // two code units each.
        "😀".repeat(640),
        // white space around it does not count, and is left for the store to remove.
        format!(" \t{}\u{3000}\r\n", "a".repeat(1280)),
    ] {
        let taken = set(&token).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(taken["token"], token);
    }
    for token in [
        String::new(),
        " \t\r\n\u{3000}".to_string(),
        "a".repeat(1281),
        "😀".repeat(641),
        PLANTED.repeat(200),
    ] {
        let error = set(&token).unwrap_err();
        assert_eq!(error.reason(), ReasonCode::TokenInvalid);
        assert_eq!(error.category(), Category::InvalidInput);
        assert_eq!(error.place(), "params.token");
        for form in [format!("{error}"), format!("{error:#?}")] {
            assert!(!form.contains(PLANTED), "{form}");
        }
    }
}

/// a client that checks what it reads by these schemas still takes it from a core
/// whose limits were raised.
#[test]
fn no_schema_of_a_result_a_topic_or_an_error_states_a_text_limit() {
    fn limits(schema: &Value) -> bool {
        match schema {
            Value::Object(rules) => rules.iter().any(|(keyword, rule)| {
                ["minLength", "maxLength", "pattern", "x-limit"].contains(&keyword.as_str())
                    || limits(rule)
            }),
            Value::Array(items) => items.iter().any(limits),
            _ => false,
        }
    }
    let description = describe();
    for method in &description.methods {
        assert!(!limits(&method.result), "{}", method.name);
    }
    for topic in &description.topics {
        assert!(!limits(&topic.update), "{}", topic.name);
    }
    assert!(!limits(&description.errors.data));
}

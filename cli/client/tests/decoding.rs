//! what the core reads: parameters are refused for a name or a word it does not know
//! and for a wrong value, each with a place and no text of the request.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use crewshed_client::catalogue::describe;
use crewshed_client::envelope::{Id, JsonRpc, Outcome, Request, Response, Unreadable};
use crewshed_client::error::{Category, RpcError};
use crewshed_client::loss::{Accept, Loss, RunnerRef};
use crewshed_client::params::{
    CancelParams, HelloParams, NoParams, OperationParams, ParamError, Params, RemoveTokenParams,
    SetTokenParams, StartForm, StartParams, StateWaitParams, StopMode, StopParams, SubscribeParams,
    UnsubscribeParams, decode,
};
use crewshed_client::token::Owner;
use serde_json::{Value, json};

/// text that must appear in nothing a refusal holds, as a name and as a value.
const PLANTED: &str = "ghp_PlantedSecret0123456789";

/// the refusal of `params`, checked to hold no planted text.
fn refusal<P: Params + std::fmt::Debug>(params: &Value) -> (&'static str, String) {
    let error = decode::<P>(Some(params)).unwrap_err();
    check_silent(&error);
    let reason = match serde_json::to_value(error.reason())
        .unwrap()
        .as_str()
        .unwrap()
    {
        "unknown_parameter" => "unknown_parameter",
        "unknown_word" => "unknown_word",
        "invalid_parameter" => "invalid_parameter",
        other => panic!("{other}"),
    };
    let category = if reason == "invalid_parameter" {
        Category::InvalidInput
    } else {
        Category::Unsupported
    };
    assert_eq!(error.category(), category);
    (reason, error.place().to_string())
}

fn check_silent(error: &ParamError) {
    let answer = RpcError::from(error.clone());
    assert_eq!(answer.code, -32602);
    assert_eq!(answer.data.place.as_deref(), Some(error.place()));
    for form in [
        format!("{error}"),
        format!("{error:?}"),
        format!("{error:#?}"),
        format!("{answer:?}"),
        serde_json::to_string(&answer).unwrap(),
    ] {
        assert!(!form.contains("Planted"), "{form}");
    }
}

fn is(reason: &'static str, place: &str) -> (&'static str, String) {
    (reason, place.to_string())
}

#[test]
fn an_unknown_parameter_is_unsupported_at_what_holds_it() {
    let extra = |mut params: Value| {
        params[PLANTED] = json!(PLANTED);
        params
    };
    let unknown = is("unknown_parameter", "params");
    assert_eq!(refusal::<NoParams>(&extra(json!({}))), unknown);
    assert_eq!(
        refusal::<StopParams>(&extra(json!({"mode": "now"}))),
        unknown
    );
    assert_eq!(refusal::<StartParams>(&extra(json!({}))), unknown);
    assert_eq!(
        refusal::<StateWaitParams>(&extra(json!({"state_revision": 1}))),
        unknown
    );
    assert_eq!(
        refusal::<SubscribeParams>(&extra(json!({"topic": "state"}))),
        unknown
    );
    // a parameter of a later issue.
    assert_eq!(
        refusal::<SubscribeParams>(&json!({"topic": "state", "log": "x"})),
        unknown
    );
    assert_eq!(
        refusal::<UnsubscribeParams>(&extra(json!({"subscription": "s"}))),
        unknown
    );
    assert_eq!(
        refusal::<OperationParams>(&extra(json!({"operation": "1"}))),
        unknown
    );
    assert_eq!(
        refusal::<CancelParams>(&extra(json!({"operation": "1"}))),
        unknown
    );
    assert_eq!(
        refusal::<SetTokenParams>(&extra(json!({"repository": "o/r", "token": "t"}))),
        unknown
    );
    assert_eq!(
        refusal::<RemoveTokenParams>(&extra(json!({"organization": "o"}))),
        unknown
    );
    assert_eq!(
        refusal::<HelloParams>(&json!({
            "versions": [3],
            "client": {"kind": "gui", "name": "g", "version": "1", PLANTED: 1}
        })),
        is("unknown_parameter", "params.client")
    );
}

#[test]
fn an_unknown_parameter_of_a_nested_value_has_its_place() {
    let place = |accept: Value| refusal::<StopParams>(&json!({"accept": accept}));
    assert_eq!(
        place(json!({"loss": {PLANTED: [1]}})),
        is("unknown_parameter", "params.accept.loss")
    );
    // a field of a later issue.
    assert_eq!(
        place(json!({"loss": {"return": "due"}})),
        is("unknown_parameter", "params.accept.loss")
    );
    assert_eq!(
        place(json!({"loss": {"runners": [
            {"pool": "web", "slot": 1},
            {"pool": "web", "slot": 2, PLANTED: PLANTED}
        ]}})),
        is("unknown_parameter", "params.accept.loss.runners[1]")
    );
    assert_eq!(
        place(json!({"loss": {"tokens": [{"repository": "o/r", PLANTED: 1}]}})),
        is("unknown_parameter", "params.accept.loss.tokens[0]")
    );
    assert_eq!(
        place(json!({PLANTED: 1})),
        is("unknown_parameter", "params.accept")
    );
    assert_eq!(
        place(json!({"loss": {}, PLANTED: 1})),
        is("unknown_parameter", "params.accept")
    );
}

#[test]
fn an_unknown_word_is_unsupported() {
    assert_eq!(
        refusal::<StopParams>(&json!({"mode": PLANTED})),
        is("unknown_word", "params.mode")
    );
    assert_eq!(
        refusal::<StopParams>(&json!({"accept": PLANTED})),
        is("unknown_word", "params.accept")
    );
    // the forms and topics of later issues.
    for form in ["at_login", "if_wanted"] {
        assert_eq!(
            refusal::<StartParams>(&json!({"form": form})),
            is("unknown_word", "params.form")
        );
    }
    for topic in ["github", "logs"] {
        assert_eq!(
            refusal::<SubscribeParams>(&json!({"topic": topic})),
            is("unknown_word", "params.topic")
        );
    }
}

#[test]
fn a_wrong_or_missing_value_is_invalid_input() {
    let invalid = |place: &str| is("invalid_parameter", place);
    for params in [json!([]), json!([PLANTED]), json!(PLANTED), json!(1)] {
        assert_eq!(refusal::<NoParams>(&params), invalid("params"));
        assert_eq!(refusal::<StopParams>(&params), invalid("params"));
        assert_eq!(refusal::<SetTokenParams>(&params), invalid("params"));
    }
    for (params, place) in [
        (json!({"mode": 1}), "params.mode"),
        (json!({"mode": {"now": PLANTED}}), "params.mode"),
        (json!({"preview": PLANTED}), "params.preview"),
        (
            json!({"wait_limit_seconds": PLANTED}),
            "params.wait_limit_seconds",
        ),
        (
            json!({"mode": "after_jobs", "wait_limit_seconds": 0}),
            "params.wait_limit_seconds",
        ),
        (
            json!({"mode": "after_jobs", "wait_limit_seconds": -1}),
            "params.wait_limit_seconds",
        ),
        (
            json!({"mode": "after_jobs", "wait_limit_seconds": 1.5}),
            "params.wait_limit_seconds",
        ),
        // only a stop that waits takes a limit.
        (
            json!({"wait_limit_seconds": 5}),
            "params.wait_limit_seconds",
        ),
        (
            json!({"mode": "if_idle", "wait_limit_seconds": 5}),
            "params.wait_limit_seconds",
        ),
        (json!({"request_key": 5}), "params.request_key"),
        (
            json!({"accept": {"max_failed_jobs": -1}}),
            "params.accept.max_failed_jobs",
        ),
        (
            json!({"accept": {"max_failed_jobs": PLANTED}}),
            "params.accept.max_failed_jobs",
        ),
        (json!({"accept": {}}), "params.accept"),
        (json!({"accept": {"loss": PLANTED}}), "params.accept.loss"),
        (json!({"accept": {"loss": []}}), "params.accept.loss"),
        (json!({"accept": {"any": null}}), "params.accept"),
        (json!({"accept": "loss"}), "params.accept"),
        (
            json!({"accept": {"loss": {"runners": [{"pool": PLANTED, "slot": PLANTED}]}}}),
            "params.accept.loss.runners[0].slot",
        ),
        (
            json!({"accept": {"loss": {"runners": [{"pool": "web"}]}}}),
            "params.accept.loss.runners[0].slot",
        ),
        (
            json!({"accept": {"loss": {"tokens": [{}]}}}),
            "params.accept.loss.tokens[0]",
        ),
    ] {
        assert_eq!(refusal::<StopParams>(&params), invalid(place), "{params}");
    }
    assert_eq!(
        refusal::<SubscribeParams>(&json!({})),
        invalid("params.topic")
    );
    assert_eq!(
        refusal::<HelloParams>(&json!({"versions": [3]})),
        invalid("params.client")
    );
    assert_eq!(
        refusal::<HelloParams>(&json!({
            "versions": [PLANTED],
            "client": {"kind": "gui", "name": "g", "version": "1"}
        })),
        invalid("params.versions[0]")
    );
    for params in [
        json!({"token": PLANTED}),
        json!({"repository": PLANTED, "organization": PLANTED, "token": PLANTED}),
    ] {
        assert_eq!(refusal::<SetTokenParams>(&params), invalid("params"));
    }
    assert_eq!(
        refusal::<SetTokenParams>(&json!({"repository": "o/r", "token": 5})),
        invalid("params.token")
    );
    assert_eq!(
        refusal::<SetTokenParams>(&json!({"repository": "o/r"})),
        invalid("params.token")
    );
    assert_eq!(refusal::<RemoveTokenParams>(&json!({})), invalid("params"));
}

#[test]
fn what_is_unknown_is_refused_before_any_limit_counts() {
    // names are read in sorted order, so one that sorts before a field would be
    // refused before the field is read at all.
    const SORTS_LAST: &str = "zz_ghp_PlantedSecret0123456789";
    assert_eq!(
        refusal::<StartParams>(&json!({"request_key": "", SORTS_LAST: 1})),
        is("unknown_parameter", "params")
    );
    assert_eq!(
        refusal::<HelloParams>(&json!({
            "versions": [3],
            "client": {"kind": "", "name": "", "version": "", SORTS_LAST: 1}
        })),
        is("unknown_parameter", "params.client")
    );
}

#[test]
fn a_request_key_is_at_most_200_characters() {
    // characters, not bytes.
    let longest = "é".repeat(200);
    let params = json!({ "request_key": longest });
    assert!(decode::<StartParams>(Some(&params)).is_ok());
    assert!(decode::<StopParams>(Some(&params)).is_ok());
    let longer = json!({ "request_key": format!("{longest}é") });
    let invalid = is("invalid_parameter", "params.request_key");
    assert_eq!(refusal::<StartParams>(&longer), invalid);
    assert_eq!(refusal::<StopParams>(&longer), invalid);
}

#[test]
fn good_parameters_are_read() {
    assert_eq!(decode::<NoParams>(None).unwrap(), NoParams {});
    assert_eq!(decode::<StopParams>(None).unwrap(), StopParams::default());
    let start = decode::<StartParams>(Some(&json!({"form": "plain"}))).unwrap();
    assert_eq!(start.form, StartForm::Plain);
    let stop = decode::<StopParams>(Some(&json!({
        "mode": "after_jobs",
        "wait_limit_seconds": 60,
        "request_key": null,
        "accept": {"loss": {"running_jobs": [{"pool": "web", "slot": 2}]}}
    })))
    .unwrap();
    assert_eq!(stop.mode, StopMode::AfterJobs);
    assert_eq!(
        stop.accept,
        Accept::Loss(Loss {
            running_jobs: vec![RunnerRef {
                pool: "web".to_string(),
                slot: 2
            }],
            ..Loss::default()
        })
    );
    // a kind that the core does not know is taken.
    let hello = decode::<HelloParams>(Some(&json!({
        "versions": [3, 4],
        "client": {"kind": "something_else", "name": "x", "version": "1"}
    })))
    .unwrap();
    assert_eq!(hello.client.kind, "something_else");
    let set =
        decode::<SetTokenParams>(Some(&json!({"organization": "o", "token": PLANTED}))).unwrap();
    assert_eq!(set.owner, Owner::Organization("o".to_string()));
    assert_eq!(set.token.expose(), PLANTED);
    for form in [format!("{set:?}"), format!("{set:#?}")] {
        assert!(!form.contains("Planted"), "{form}");
        assert!(form.contains("<redacted>"), "{form}");
    }
}

#[test]
fn a_name_repeated_in_params_makes_the_request_invalid() {
    let line = |params: &str| {
        format!(r#"{{"jsonrpc":"2.0","id":1,"method":"core.stop","params":{params}}}"#)
    };
    for params in [
        r#"{"accept":"none","accept":"any"}"#,
        r#"{"Planted":1,"Planted":1}"#,
        // the same name, once escaped.
        r#"{"Planted":1,"\u0050lanted":2}"#,
        r#"{"accept":{"loss":{"build":true,"build":false}}}"#,
        r#"{"accept":{"loss":{"runners":[{"pool":"a","slot":1},{"Planted":1,"Planted":2}]}}}"#,
        r#"[[{"mode":"now","mode":"now"}]]"#,
    ] {
        assert_eq!(
            Request::read(&line(params)),
            Err(Unreadable::NotARequest),
            "{params}"
        );
    }
    // the same name in two objects is no repeat, and every value is kept.
    let params = concat!(
        r#"{"a":[{"b":1},{"b":-1}],"b":{"b":1.5,"c":null,"d":true,"#,
        r#""e":"x","f":18446744073709551615}}"#
    );
    let request = Request::read(&line(params)).unwrap();
    assert_eq!(
        request.params,
        Some(serde_json::from_str::<Value>(params).unwrap())
    );
    let request = Request::read(&line("null")).unwrap();
    assert_eq!(request.params, None);
}

#[test]
fn a_line_that_is_not_json_is_told_from_an_invalid_request() {
    for line in [
        "",
        "[oops",
        "[",
        "12abc",
        r#"{"jsonrpc":"1.0" oops"#,
        r#"{"jsonrpc":"2.0","id":1,"method":"core.ping"} {}"#,
    ] {
        assert_eq!(Request::read(line), Err(Unreadable::NotJson), "{line}");
    }
    let deep = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"core.ping","params":{}{}}}"#,
        "[".repeat(200),
        "]".repeat(200)
    );
    for line in [
        "12",
        "null",
        r#"{"jsonrpc":"1.0","id":1,"method":"core.ping"}"#,
        r#"{"jsonrpc":"2.0","id":1}"#,
        r#"{"jsonrpc":"2.0","id":1,"id":2,"method":"core.ping"}"#,
        r#"[{"jsonrpc":"2.0","id":1,"method":"core.ping"}]"#,
        r#"{"jsonrpc":"2.0","id":null,"method":"core.ping"}"#,
        r#"{"jsonrpc":"2.0","id":1.5,"method":"core.ping"}"#,
        r#"{"jsonrpc":"2.0","id":18446744073709551616,"method":"core.ping"}"#,
        // the members' values, in their order.
        r#" ["2.0",1,"core.ping",null]"#,
        &deep,
    ] {
        assert_eq!(Request::read(line), Err(Unreadable::NotARequest), "{line}");
    }
    let id = |id: &str| {
        Request::read(&format!(r#"{{"jsonrpc":"2.0",{id}"method":"core.ping"}}"#))
            .unwrap()
            .id
    };
    assert_eq!(id(""), None);
    assert_eq!(
        id(r#""id":18446744073709551615,"#),
        Some(Id::Number(u64::MAX.into()))
    );
    assert_eq!(id(r#""id":-1,"#), Some(Id::Number((-1).into())));
}

#[test]
fn an_id_holds_at_most_200_characters_of_text_or_an_integer_of_64_bits() {
    let read = |id: &str| {
        Request::read(&format!(
            r#"{{"jsonrpc":"2.0","id":{id},"method":"core.ping"}}"#
        ))
    };
    // each character is two bytes, so bytes are not what is counted
    let longest = "\u{e9}".repeat(200);
    let taken = read(&format!(r#""{longest}""#)).unwrap();
    assert_eq!(taken.id, Some(Id::Text(longest.clone())));
    assert_eq!(
        read(&format!("\"{longest}\u{e9}\"")),
        Err(Unreadable::IdTooLong)
    );
    assert_eq!(read(r#""""#).unwrap().id, Some(Id::Text(String::new())));
    // a number of any more digits than 64 bits hold, however many
    for digits in [21, 400, 100_000] {
        assert_eq!(read(&"9".repeat(digits)), Err(Unreadable::NotARequest));
    }
}

#[test]
fn the_debug_form_of_a_request_shows_no_text_of_the_request_but_a_known_method() {
    let request = |id: Id, method: &str| Request {
        jsonrpc: JsonRpc::V2,
        id: Some(id),
        method: method.to_string(),
        params: Some(json!({"repository": "o/r", "token": PLANTED})),
    };
    let text = || Id::Text(PLANTED.to_string());
    let response = Response {
        jsonrpc: JsonRpc::V2,
        id: Some(text()),
        outcome: Outcome::Result(json!({})),
    };
    for form in [
        format!("{:?}", request(text(), PLANTED)),
        format!("{:#?}", request(text(), PLANTED)),
        format!("{:?}", text()),
        format!("{response:?}"),
        format!("{response:#?}"),
    ] {
        assert!(!form.contains("Planted"), "{form}");
        assert!(form.contains("<redacted>"), "{form}");
    }
    for method in describe().methods {
        let form = format!("{:?}", request(Id::Number(3.into()), &method.name));
        assert!(form.contains(&method.name), "{form}");
        assert!(form.contains("Number(Number(3))"), "{form}");
        assert!(!form.contains("Planted"), "{form}");
    }
}

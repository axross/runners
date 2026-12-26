//! the errors the core answers with. none of them holds anything of the request.

use crewshed_client::error::{ErrorData, ReasonCode, RpcError, code};

/// boxed, since an error's data can hold a whole loss.
fn with(number: i64, reason: ReasonCode, message: &str, next_step: Option<&str>) -> Box<RpcError> {
    Box::new(RpcError {
        code: number,
        message: message.to_string(),
        data: ErrorData {
            next_step: next_step.map(str::to_string),
            ..ErrorData::new(reason)
        },
    })
}

/// an error with the code that every error has that JSON-RPC reserves none for.
fn refusal(reason: ReasonCode, message: &str, next_step: &str) -> Box<RpcError> {
    with(code::SERVER_ERROR, reason, message, Some(next_step))
}

pub(super) fn not_json() -> Box<RpcError> {
    with(
        code::PARSE_ERROR,
        ReasonCode::InvalidMessage,
        "the line is not JSON",
        None,
    )
}

pub(super) fn not_a_request() -> Box<RpcError> {
    with(
        code::INVALID_REQUEST,
        ReasonCode::InvalidMessage,
        "the message is not a JSON-RPC request of protocol version 3",
        None,
    )
}

/// a request whose text `id` is past its limit.
pub(super) fn id_too_long() -> Box<RpcError> {
    let mut error = not_a_request();
    error.data.place = Some("id".to_string());
    error
}

pub(super) fn unknown_method() -> Box<RpcError> {
    with(
        code::METHOD_NOT_FOUND,
        ReasonCode::UnknownMethod,
        "this core does not serve the method",
        None,
    )
}

pub(super) fn fault() -> Box<RpcError> {
    with(
        code::INTERNAL_ERROR,
        ReasonCode::CoreFault,
        "the core failed to answer",
        None,
    )
}

pub(super) fn handshake_required() -> Box<RpcError> {
    refusal(
        ReasonCode::HandshakeRequired,
        "the first request of a connection is core.hello",
        "Send core.hello first.",
    )
}

pub(super) fn no_common_version() -> Box<RpcError> {
    refusal(
        ReasonCode::NoCommonVersion,
        "the core serves none of the client's versions, and takes only the methods that \
         keep their form across versions",
        "Stop this core, or use a client of its version.",
    )
}

pub(super) fn core_stopping() -> Box<RpcError> {
    refusal(
        ReasonCode::CoreStopping,
        "the core is stopping",
        "Try again once it has stopped.",
    )
}

pub(super) fn too_many_connections() -> Box<RpcError> {
    refusal(
        ReasonCode::TooManyConnections,
        "the core has the most connections it serves",
        "Close a connection, or try again later.",
    )
}

pub(super) fn too_slow() -> Box<RpcError> {
    refusal(
        ReasonCode::TooSlow,
        "a message could not be written in time, so the connection is closed",
        "Connect again and read what the core sends.",
    )
}

pub(super) fn message_too_long() -> Box<RpcError> {
    refusal(
        ReasonCode::MessageTooLong,
        "the message is longer than the core reads",
        "Send a shorter message.",
    )
}

pub(super) fn answer_too_large() -> Box<RpcError> {
    refusal(
        ReasonCode::AnswerTooLarge,
        "the answer does not fit in a message",
        "Ask for less.",
    )
}

pub(super) fn subscription_limit() -> Box<RpcError> {
    refusal(
        ReasonCode::SubscriptionLimit,
        "the connection has the most subscriptions it may hold",
        "End a subscription first.",
    )
}

pub(super) fn wait_limit() -> Box<RpcError> {
    refusal(
        ReasonCode::WaitLimit,
        "the connection has the most waiting requests it may hold",
        "Read the answer of one that waits first.",
    )
}

pub(super) fn not_cancellable() -> Box<RpcError> {
    refusal(
        ReasonCode::NotCancellable,
        "the operation cannot be cancelled",
        "Wait for it to finish.",
    )
}

/// the error for an operation's id or a request key that is refused.
pub(super) fn operation(reason: ReasonCode) -> Box<RpcError> {
    match reason {
        ReasonCode::RequestKeyReused => refusal(
            reason,
            "the request key was used for another request",
            "Use a new request key.",
        ),
        ReasonCode::EarlierRun => refusal(
            reason,
            "the operation belongs to an earlier run of the core",
            "Read the state to see how things stand.",
        ),
        _ => refusal(
            reason,
            "the core has no such operation",
            "List the operations.",
        ),
    }
}

/// a subscription that the connection does not hold, at the parameter that names it.
pub(super) fn unknown_subscription() -> Box<RpcError> {
    let mut error = with(
        code::INVALID_PARAMS,
        ReasonCode::InvalidParameter,
        "the connection holds no such subscription",
        None,
    );
    error.data.place = Some("params.subscription".to_string());
    error
}

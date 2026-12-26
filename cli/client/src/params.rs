//! what the core reads: the parameters of each method. [`decode`] is strict where a
//! client's reading is tolerant: an unknown name or word is `unsupported`, a wrong
//! value is `invalid_input`, and the refusal holds a place and no text of either.
//!
//! a client writes a method's parameters by serializing the same type.

use std::fmt;
use std::num::NonZeroU64;

use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::{Category, ErrorData, ReasonCode, RpcError, code};
use crate::limits::{self, Limit};
use crate::loss::Accept;
use crate::strict::{self, Strict};
use crate::token::{NotOneOwner, Owner, Token, one_owner};

/// the most characters, as Unicode scalar values, of a `request_key`.
pub const MAX_REQUEST_KEY_CHARS: usize = 200;

/// the parameters of one method or several.
pub trait Params: DeserializeOwned + Serialize + JsonSchema {
    /// the rules that the shape of the parameters does not express.
    ///
    /// # Errors
    ///
    /// a value that breaks one, at its place.
    fn check(&self) -> Result<(), ParamError> {
        Ok(())
    }
}

/// reads a request's `params`; a request without any has no parameter.
///
/// # Errors
///
/// a name or a word that the method does not know, or a value that is wrong.
pub fn decode<P: Params>(params: Option<&Value>) -> Result<P, ParamError> {
    let none = Value::Object(Map::new());
    let decoded = P::deserialize(Strict(params.unwrap_or(&none))).map_err(ParamError::from)?;
    decoded.check()?;
    Ok(decoded)
}

/// why a request's parameters are refused. it holds no text of the request: its place
/// is made of the names that the method takes and of positions in lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamError {
    reason: ReasonCode,
    place: String,
}

impl ParamError {
    fn invalid(place: &str) -> Self {
        Self {
            reason: ReasonCode::InvalidParameter,
            place: place.to_string(),
        }
    }

    /// `unknown_parameter`, `unknown_word`, `invalid_parameter` or `token_invalid`.
    #[must_use]
    pub fn reason(&self) -> ReasonCode {
        self.reason
    }

    #[must_use]
    pub fn category(&self) -> Category {
        self.reason.category()
    }

    /// such as `params.accept.loss.runners[0].slot`; for an unknown name, what holds
    /// it, such as `params`.
    #[must_use]
    pub fn place(&self) -> &str {
        &self.place
    }

    fn message(&self) -> &'static str {
        match self.reason {
            ReasonCode::UnknownParameter => "a parameter is not one that this method takes",
            ReasonCode::UnknownWord => "a word is not one that this parameter takes",
            _ => "a parameter has a wrong value or is missing",
        }
    }
}

impl fmt::Display for ParamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}, at {}", self.message(), self.place)
    }
}

impl std::error::Error for ParamError {}

impl From<strict::Refusal> for ParamError {
    fn from(refusal: strict::Refusal) -> Self {
        Self {
            reason: refusal.reason(),
            place: refusal.place(),
        }
    }
}

/// the answer to the request.
impl From<ParamError> for RpcError {
    fn from(error: ParamError) -> Self {
        Self {
            code: code::INVALID_PARAMS,
            message: error.message().to_string(),
            data: ErrorData {
                place: Some(error.place),
                ..ErrorData::new(error.reason)
            },
        }
    }
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// refuses a text that is outside its limit, at its place.
fn within(limit: Limit, text: &str, place: impl FnOnce() -> String) -> Result<(), ParamError> {
    if limit.takes(text) {
        Ok(())
    } else {
        Err(ParamError::invalid(&place()))
    }
}

fn check_request_key(key: Option<&String>) -> Result<(), ParamError> {
    key.map_or(Ok(()), |key| {
        within(limits::REQUEST_KEY, key, || {
            "params.request_key".to_string()
        })
    })
}

fn check_operation(id: &str) -> Result<(), ParamError> {
    within(limits::OPERATION, id, || "params.operation".to_string())
}

/// the name of a token's owner, which `holder` holds.
fn check_owner(owner: &Owner, holder: &str) -> Result<(), ParamError> {
    let (limit, text, name) = match owner {
        Owner::Repository(text) => (limits::REPOSITORY, text, "repository"),
        Owner::Organization(text) => (limits::ORGANIZATION, text, "organization"),
    };
    within(limit, text, || format!("{holder}.{name}"))
}

/// the names that an accepted loss holds.
fn check_accept(accept: &Accept) -> Result<(), ParamError> {
    let Accept::Loss(loss) = accept else {
        return Ok(());
    };
    for (list, runners) in [
        ("runners", &loss.runners),
        ("running_jobs", &loss.running_jobs),
        ("unknown_jobs", &loss.unknown_jobs),
    ] {
        for (index, runner) in runners.iter().enumerate() {
            within(limits::POOL, &runner.pool, || {
                format!("params.accept.loss.{list}[{index}].pool")
            })?;
        }
    }
    for (index, owner) in loss.tokens.iter().enumerate() {
        check_owner(owner, &format!("params.accept.loss.tokens[{index}]"))?;
    }
    for (index, evidence) in loss.evidence.iter().enumerate() {
        let place = |name: &str| format!("params.accept.loss.evidence[{index}].{name}");
        within(limits::POOL, &evidence.pool, || place("pool"))?;
        within(limits::EVIDENCE_NAME, &evidence.name, || place("name"))?;
    }
    Ok(())
}

/// who a client says it is, which is not proof. sent to the core, each text is within
/// its limit, and the core takes any `kind` of that form, one that it does not know
/// included.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ClientInfo {
    /// such as `command_line`.
    #[schemars(extend("x-limit" = limits::CLIENT_KIND.keywords()))]
    pub kind: String,
    #[schemars(extend("x-limit" = limits::CLIENT_NAME.keywords()))]
    pub name: String,
    #[schemars(extend("x-limit" = limits::CLIENT_VERSION.keywords()))]
    pub version: String,
}

/// how a stop treats running jobs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StopMode {
    /// running jobs fail.
    #[default]
    Now,
    /// takes no new job and waits.
    AfterJobs,
    /// refused while a job runs.
    IfIdle,
}

/// what a start makes wanted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StartForm {
    #[default]
    Plain,
}

/// what a client can subscribe to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Topic {
    State,
}

/// `core.ping`, `core.status`, `core.describe`, `state.get`, `operations.list` and
/// `tokens.list` take none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NoParams {}

impl Params for NoParams {}

/// `core.hello`, the first request of a connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HelloParams {
    /// the protocol versions the client speaks.
    pub versions: Vec<u32>,
    pub client: ClientInfo,
}

impl Params for HelloParams {
    fn check(&self) -> Result<(), ParamError> {
        let ClientInfo {
            kind,
            name,
            version,
        } = &self.client;
        let place = |field: &str| format!("params.client.{field}");
        within(limits::CLIENT_KIND, kind, || place("kind"))?;
        within(limits::CLIENT_NAME, name, || place("name"))?;
        within(limits::CLIENT_VERSION, version, || place("version"))
    }
}

/// `core.stop`, `runners.stop` and `runners.restart`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
// the schema's form of what `check` refuses: a limit, other than `null`, needs
// `after_jobs`.
#[schemars(extend(
    "if" = {
        "required": ["wait_limit_seconds"],
        "properties": {"wait_limit_seconds": {"type": "integer"}}
    },
    "then" = {"required": ["mode"], "properties": {"mode": {"const": "after_jobs"}}}
))]
pub struct StopParams {
    #[serde(default, skip_serializing_if = "is_default")]
    pub mode: StopMode,
    /// with `after_jobs` only: how long to wait before the remaining jobs fail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_limit_seconds: Option<NonZeroU64>,
    /// answers what would be lost and changes nothing.
    #[serde(default, skip_serializing_if = "is_default")]
    pub preview: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub accept: Accept,
    /// the caller's own: a repeat with the same one returns the first operation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-limit" = limits::REQUEST_KEY.keywords()))]
    pub request_key: Option<String>,
}

impl Params for StopParams {
    fn check(&self) -> Result<(), ParamError> {
        if self.wait_limit_seconds.is_some() && self.mode != StopMode::AfterJobs {
            return Err(ParamError::invalid("params.wait_limit_seconds"));
        }
        check_accept(&self.accept)?;
        check_request_key(self.request_key.as_ref())
    }
}

/// `runners.start`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartParams {
    #[serde(default, skip_serializing_if = "is_default")]
    pub form: StartForm,
    /// the caller's own: a repeat with the same one returns the first operation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-limit" = limits::REQUEST_KEY.keywords()))]
    pub request_key: Option<String>,
}

impl Params for StartParams {
    fn check(&self) -> Result<(), ParamError> {
        check_request_key(self.request_key.as_ref())
    }
}

/// `state.wait`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StateWaitParams {
    /// the revision the answered state has reached.
    pub state_revision: u64,
}

impl Params for StateWaitParams {}

/// `events.subscribe`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SubscribeParams {
    pub topic: Topic,
}

impl Params for SubscribeParams {}

/// `events.unsubscribe`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UnsubscribeParams {
    #[schemars(extend("x-limit" = limits::SUBSCRIPTION.keywords()))]
    pub subscription: String,
}

impl Params for UnsubscribeParams {
    fn check(&self) -> Result<(), ParamError> {
        within(limits::SUBSCRIPTION, &self.subscription, || {
            "params.subscription".to_string()
        })
    }
}

/// `operations.get` and `operations.wait`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OperationParams {
    /// its id.
    #[schemars(extend("x-limit" = limits::OPERATION.keywords()))]
    pub operation: String,
}

impl Params for OperationParams {
    fn check(&self) -> Result<(), ParamError> {
        check_operation(&self.operation)
    }
}

/// `operations.cancel`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CancelParams {
    /// its id.
    #[schemars(extend("x-limit" = limits::OPERATION.keywords()))]
    pub operation: String,
    /// answers what would be lost and changes nothing.
    #[serde(default, skip_serializing_if = "is_default")]
    pub preview: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub accept: Accept,
}

impl Params for CancelParams {
    fn check(&self) -> Result<(), ParamError> {
        check_operation(&self.operation)?;
        check_accept(&self.accept)
    }
}

/// `tokens.set`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "SetFields", into = "SetFields")]
pub struct SetTokenParams {
    pub owner: Owner,
    pub token: Token,
}

impl Params for SetTokenParams {
    fn check(&self) -> Result<(), ParamError> {
        check_owner(&self.owner, "params")?;
        if limits::takes_token(self.token.expose()) {
            Ok(())
        } else {
            Err(ParamError {
                reason: ReasonCode::TokenInvalid,
                place: "params.token".to_string(),
            })
        }
    }
}

/// the name of the token's owner and the token.
#[derive(Serialize, Deserialize, JsonSchema)]
#[schemars(extend("oneOf" = one_owner()))]
struct SetFields {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-limit" = limits::REPOSITORY.keywords()))]
    repository: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-limit" = limits::ORGANIZATION.keywords()))]
    organization: Option<String>,
    token: Token,
}

impl TryFrom<SetFields> for SetTokenParams {
    type Error = NotOneOwner;

    fn try_from(fields: SetFields) -> Result<Self, NotOneOwner> {
        Ok(Self {
            owner: Owner::from_fields(fields.repository, fields.organization)?,
            token: fields.token,
        })
    }
}

impl From<SetTokenParams> for SetFields {
    fn from(params: SetTokenParams) -> Self {
        let (repository, organization) = params.owner.into_fields();
        Self {
            repository,
            organization,
            token: params.token,
        }
    }
}

/// `tokens.remove`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "RemoveFields", into = "RemoveFields")]
pub struct RemoveTokenParams {
    pub owner: Owner,
    pub preview: bool,
    pub accept: Accept,
}

impl Params for RemoveTokenParams {
    fn check(&self) -> Result<(), ParamError> {
        check_owner(&self.owner, "params")?;
        check_accept(&self.accept)
    }
}

/// the name of the token's owner, and the shared parameters of a destructive method.
#[derive(Serialize, Deserialize, JsonSchema)]
#[schemars(extend("oneOf" = one_owner()))]
struct RemoveFields {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-limit" = limits::REPOSITORY.keywords()))]
    repository: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-limit" = limits::ORGANIZATION.keywords()))]
    organization: Option<String>,
    /// answers what would be lost and changes nothing.
    #[serde(default, skip_serializing_if = "is_default")]
    preview: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    accept: Accept,
}

impl TryFrom<RemoveFields> for RemoveTokenParams {
    type Error = NotOneOwner;

    fn try_from(fields: RemoveFields) -> Result<Self, NotOneOwner> {
        Ok(Self {
            owner: Owner::from_fields(fields.repository, fields.organization)?,
            preview: fields.preview,
            accept: fields.accept,
        })
    }
}

impl From<RemoveTokenParams> for RemoveFields {
    fn from(params: RemoveTokenParams) -> Self {
        let (repository, organization) = params.owner.into_fields();
        Self {
            repository,
            organization,
            preview: params.preview,
            accept: params.accept,
        }
    }
}

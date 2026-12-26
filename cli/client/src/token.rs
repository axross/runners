//! tokens: whose they are, what the store holds, and the one message that carries one.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::Reason;
use crate::limits;

/// a token, which is written and never read back. sent to the core, it has 1 to 1,280
/// UTF-16 code units once the white space around it is removed, which this schema
/// cannot express.
// `Debug` never shows it and it has no `Display`: serializing it is the one way out.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
#[schemars(extend("writeOnly" = true))]
pub struct Token(String);

impl Token {
    #[must_use]
    pub fn new(token: String) -> Self {
        Self(token)
    }

    /// the token itself, for the store.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

/// whose a token is, on the wire as `repository` (`owner/name`) or `organization`
/// (the login).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "OwnerFields", into = "OwnerFields")]
pub enum Owner {
    Repository(String),
    Organization(String),
}

/// the schema's rule that one of the two names is there: as decoding takes them, a
/// `null` one is not.
pub(crate) fn one_owner() -> Value {
    let named = |name: &str| json!({"required": [name], "properties": {name: {"type": "string"}}});
    json!([named("repository"), named("organization")])
}

/// exactly one of the two names a token's owner.
#[derive(Serialize, Deserialize, JsonSchema)]
#[schemars(extend("oneOf" = one_owner()))]
struct OwnerFields {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-limit" = limits::REPOSITORY.keywords()))]
    repository: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-limit" = limits::ORGANIZATION.keywords()))]
    organization: Option<String>,
}

/// why two fields name no owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NotOneOwner;

impl fmt::Display for NotOneOwner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("exactly one of repository and organization names the owner")
    }
}

impl Owner {
    pub(crate) fn from_fields(
        repository: Option<String>,
        organization: Option<String>,
    ) -> Result<Self, NotOneOwner> {
        match (repository, organization) {
            (Some(repository), None) => Ok(Self::Repository(repository)),
            (None, Some(organization)) => Ok(Self::Organization(organization)),
            _ => Err(NotOneOwner),
        }
    }

    pub(crate) fn into_fields(self) -> (Option<String>, Option<String>) {
        match self {
            Self::Repository(repository) => (Some(repository), None),
            Self::Organization(organization) => (None, Some(organization)),
        }
    }
}

impl TryFrom<OwnerFields> for Owner {
    type Error = NotOneOwner;

    fn try_from(fields: OwnerFields) -> Result<Self, NotOneOwner> {
        Self::from_fields(fields.repository, fields.organization)
    }
}

impl From<Owner> for OwnerFields {
    fn from(owner: Owner) -> Self {
        let (repository, organization) = owner.into_fields();
        Self {
            repository,
            organization,
        }
    }
}

/// a repository or an organization that the configuration names, and what the store
/// holds for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TokenEntry {
    #[serde(flatten)]
    pub owner: Owner,
    /// true also for a token that is stored and cannot be read.
    pub has_token: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_error: Option<TokenError>,
    /// the pools that use the token.
    pub pools: Vec<String>,
}

/// why a stored token cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TokenError {
    /// `token_unreadable`.
    pub reason: Reason,
    /// how to repair it.
    pub next_step: String,
}

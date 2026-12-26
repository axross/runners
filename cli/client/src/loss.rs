//! what a destructive request would lose, and how a request accepts it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::limits;
use crate::token::Owner;

/// what a request would lose: the answer to a preview, and what `accept.loss` names.
/// a list or a boolean that is left out names no loss.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Loss {
    /// runners that would stop and not return.
    pub runners: Vec<RunnerRef>,
    /// runners whose job would fail.
    pub running_jobs: Vec<RunnerRef>,
    /// runners that the request would end and whose job state is not known.
    pub unknown_jobs: Vec<RunnerRef>,
    /// whether a build would end.
    pub build: bool,
    /// whether a start would end.
    pub start: bool,
    /// whose tokens would go.
    pub tokens: Vec<Owner>,
    /// held evidence that would go.
    pub evidence: Vec<Evidence>,
}

/// one runner of a pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunnerRef {
    #[schemars(extend("x-limit" = limits::POOL.keywords()))]
    pub pool: String,
    /// counting from 1.
    pub slot: u32,
}

/// one piece of held evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Evidence {
    #[schemars(extend("x-limit" = limits::POOL.keywords()))]
    pub pool: String,
    #[schemars(extend("x-limit" = limits::EVIDENCE_NAME.keywords()))]
    pub name: String,
}

/// the loss a request accepts; a closed set of forms.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Accept {
    /// nothing.
    #[default]
    #[serde(rename = "none")]
    Nothing,
    /// the numbers and names that a preview returned.
    Loss(Loss),
    /// any loss with at most this many failed jobs; each of `unknown_jobs` counts as
    /// one.
    MaxFailedJobs(u32),
    Any,
}

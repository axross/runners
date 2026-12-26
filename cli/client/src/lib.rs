//! the client library of the Crewshed core service: the messages of protocol
//! version 3 and their schemas, which `docs/core/protocol-v3.md` describes, and a
//! connection to a core that runs. nothing here finds, starts or serves a core.
//!
//! direction matters. what the core reads is a [`params::Params`] type, read with
//! [`params::decode`], which refuses a name or a word it does not know and never
//! repeats one. what a client reads is deserialized with serde as it is, which
//! ignores a field it does not know.

pub mod catalogue;
pub mod connection;
pub mod envelope;
pub mod error;
pub mod event;
mod limits;
pub mod loss;
pub mod operation;
pub mod params;
pub mod places;
pub mod result;
pub mod state;
mod strict;
pub mod token;

/// the protocol version these messages belong to.
pub const VERSION: u32 = 3;

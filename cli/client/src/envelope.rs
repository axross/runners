//! the JSON-RPC 2.0 envelopes, one message per line.

use std::fmt;

use serde::de::{Error as _, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Number, Value};

use crate::catalogue::METHODS;
use crate::error::RpcError;

/// the `jsonrpc` member of every message.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum JsonRpc {
    #[default]
    #[serde(rename = "2.0")]
    V2,
}

/// the most characters, as Unicode scalar values, of a text `id`.
pub const MAX_ID_CHARS: usize = 200;

/// a request's `id`, which its answer repeats. `Debug` leaves out a text one.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Id {
    Number(Number),
    Text(String),
}

impl fmt::Debug for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(number) => f.debug_tuple("Number").field(number).finish(),
            Self::Text(_) => f.write_str("Text(<redacted>)"),
        }
    }
}

/// what a client sends. `Debug` leaves out the params, since they may hold a token,
/// and a method that is not one of this version.
#[derive(Clone, PartialEq, Serialize)]
pub struct Request {
    pub jsonrpc: JsonRpc,
    /// the core never acts on a request without one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<Id>,
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

/// why a line is not read as a request. it holds no text of the line, which serde's
/// own errors quote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unreadable {
    /// [`crate::error::code::PARSE_ERROR`].
    NotJson,
    /// [`crate::error::code::INVALID_REQUEST`].
    NotARequest,
    /// [`crate::error::code::INVALID_REQUEST`], for a text `id` past
    /// [`MAX_ID_CHARS`].
    IdTooLong,
}

#[derive(Deserialize)]
struct RequestMembers {
    jsonrpc: JsonRpc,
    #[serde(default, deserialize_with = "present")]
    id: Option<Id>,
    method: String,
    #[serde(default, deserialize_with = "unique_members")]
    params: Option<Value>,
}

impl Request {
    /// reads a line, which is the one way to read a request.
    ///
    /// # Errors
    ///
    /// a line that is not JSON, or JSON that is not a valid request.
    pub fn read(line: &str) -> Result<Self, Unreadable> {
        // reading the members stops at the first wrong one, so it does not tell
        // whether the whole line is JSON.
        serde_json::from_str::<IgnoredAny>(line).map_err(|_| Unreadable::NotJson)?;
        // serde would also take an array of the members' values, in their order.
        if !line.trim_start().starts_with('{') {
            return Err(Unreadable::NotARequest);
        }
        let RequestMembers {
            jsonrpc,
            id,
            method,
            params,
        } = serde_json::from_str(line).map_err(|_| Unreadable::NotARequest)?;
        // an integer past 64 bits is held as a float too, and would not be repeated as
        // it was sent.
        if matches!(&id, Some(Id::Number(number)) if number.is_f64()) {
            return Err(Unreadable::NotARequest);
        }
        // an answer repeats the `id` and a waiting request keeps it. a number needs no
        // bound of its own, since it is refused above past 64 bits.
        if matches!(&id, Some(Id::Text(text)) if text.chars().count() > MAX_ID_CHARS) {
            return Err(Unreadable::IdTooLong);
        }
        Ok(Self {
            jsonrpc,
            id,
            method,
            params,
        })
    }
}

impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let method = if METHODS.contains(&self.method.as_str()) {
            &self.method
        } else {
            "<redacted>"
        };
        f.debug_struct("Request")
            .field("id", &self.id)
            .field("method", &method)
            .field("params", &"<redacted>")
            .finish()
    }
}

/// an `id` that is there, so `null` is not taken for none.
fn present<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Id>, D::Error> {
    Id::deserialize(deserializer).map(Some)
}

/// `params` as they are read: an object that names a member twice, at any depth, is
/// refused here, before a map keeps only the last one.
fn unique_members<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Value>, D::Error> {
    Ok(Option::<Unique>::deserialize(deserializer)?.map(|unique| unique.0))
}

/// a value in which no object names a member twice.
struct Unique(Value);

impl<'de> Deserialize<'de> for Unique {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(UniqueVisitor).map(Self)
    }
}

struct UniqueVisitor;

impl<'de> Visitor<'de> for UniqueVisitor {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_f64<E>(self, value: f64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_str<E>(self, value: &str) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut items = Vec::new();
        while let Some(Unique(item)) = seq.next_element()? {
            items.push(item);
        }
        Ok(Value::Array(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut members = Map::new();
        while let Some((name, Unique(value))) = map.next_entry::<String, Unique>()? {
            if members.insert(name, value).is_some() {
                return Err(A::Error::custom("an object names a member twice"));
            }
        }
        Ok(Value::Object(members))
    }
}

/// the answer to a request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub jsonrpc: JsonRpc,
    /// `null` for an error that answers no request.
    pub id: Option<Id>,
    #[serde(flatten)]
    pub outcome: Outcome,
}

/// an answer's `result` or `error`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Result(Value),
    Error(Box<RpcError>),
}

/// what the core sends unasked. its `method` is one of those in [`crate::event`],
/// and a reader ignores one that it does not know.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Notification {
    pub jsonrpc: JsonRpc,
    pub method: String,
    pub params: Value,
}

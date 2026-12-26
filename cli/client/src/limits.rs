//! the limit of each text that a client sends in a method's parameters, which
//! `docs/core/protocol-v3.md` lists. the check that the core applies and the keywords
//! of the parameters' JSON Schema both come from the declaration here.
//!
//! a type declares a field's limit in its schema under `x-limit`, which the catalogue
//! turns into those keywords in the schema of parameters and removes from the schema
//! of what the core writes: a type such as `ClientInfo` is used in both.

use serde_json::{Value, json};

use crate::params::MAX_REQUEST_KEY_CHARS;

const MAX_LOGIN_CHARS: usize = 100;
const MAX_REPOSITORY_NAME_CHARS: usize = 100;

/// as the core's token store counts them, so an accepted token fits the store.
const MAX_TOKEN_UTF16_UNITS: usize = 1280;

pub(crate) const CLIENT_KIND: Limit = Limit::new(1, 32, Characters::Kind);
pub(crate) const CLIENT_NAME: Limit = Limit::new(1, 64, Characters::PrintableAscii);
pub(crate) const CLIENT_VERSION: Limit = Limit::new(1, 64, Characters::VisibleAscii);
pub(crate) const REQUEST_KEY: Limit = Limit::new(1, MAX_REQUEST_KEY_CHARS, Characters::Any);
pub(crate) const OPERATION: Limit = Limit::new(1, 64, Characters::Any);
pub(crate) const SUBSCRIPTION: Limit = Limit::new(1, 64, Characters::Any);
pub(crate) const ORGANIZATION: Limit = Limit::new(1, MAX_LOGIN_CHARS, Characters::Login);
/// an owner and a name, each of which has a limit of its own.
pub(crate) const REPOSITORY: Limit = Limit::new(
    3,
    MAX_LOGIN_CHARS + 1 + MAX_REPOSITORY_NAME_CHARS,
    Characters::Repository,
);
/// as long as the configuration lets a pool's name be.
pub(crate) const POOL: Limit = Limit::new(1, 64, Characters::Any);
pub(crate) const EVIDENCE_NAME: Limit = Limit::new(1, 200, Characters::Any);

/// the length of a text, in Unicode scalar values, and the characters it takes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limit {
    min: usize,
    max: usize,
    characters: Characters,
}

impl Limit {
    const fn new(min: usize, max: usize, characters: Characters) -> Self {
        Self {
            min,
            max,
            characters,
        }
    }

    pub(crate) fn takes(self, text: &str) -> bool {
        (self.min..=self.max).contains(&text.chars().count()) && self.characters.takes(text)
    }

    /// what the limit is in JSON Schema.
    pub(crate) fn keywords(self) -> Value {
        match self.characters.pattern() {
            Some(pattern) => {
                json!({"minLength": self.min, "maxLength": self.max, "pattern": pattern})
            }
            None => json!({"minLength": self.min, "maxLength": self.max}),
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Characters {
    Any,
    /// `a` to `z`, `0` to `9` and `_`, the first a letter.
    Kind,
    /// the space included.
    PrintableAscii,
    /// printable ASCII without the space.
    VisibleAscii,
    /// ASCII letters, digits and hyphens, the first no hyphen.
    Login,
    /// a login, `/`, and ASCII letters, digits, `_`, `.` and `-` that are neither
    /// `.` nor `..`.
    Repository,
}

impl Characters {
    /// the rule of `takes`, as a regular expression that ECMA-262 and Rust's `regex`
    /// read alike. a `-` in a class is escaped, which ECMA-262's `v` flag needs.
    fn pattern(self) -> Option<String> {
        let pattern = match self {
            Self::Any => return None,
            Self::Kind => "^[a-z][a-z0-9_]*$",
            Self::PrintableAscii => "^[ -~]*$",
            Self::VisibleAscii => "^[!-~]*$",
            Self::Login => r"^[A-Za-z0-9][A-Za-z0-9\-]*$",
            Self::Repository => {
                let owner = MAX_LOGIN_CHARS - 1;
                let (name, after_a_dot) =
                    (MAX_REPOSITORY_NAME_CHARS - 1, MAX_REPOSITORY_NAME_CHARS - 2);
                // `regex` has no lookahead, so the names other than `.` and `..` are
                // listed by how many dots they start with: none, one or two.
                return Some(format!(
                    "^[A-Za-z0-9][A-Za-z0-9\\-]{{0,{owner}}}/(?:\
                     [A-Za-z0-9_\\-][A-Za-z0-9_.\\-]{{0,{name}}}|\
                     \\.[A-Za-z0-9_\\-][A-Za-z0-9_.\\-]{{0,{after_a_dot}}}|\
                     \\.\\.[A-Za-z0-9_.\\-]{{1,{after_a_dot}}})$"
                ));
            }
        };
        Some(pattern.to_string())
    }

    fn takes(self, text: &str) -> bool {
        let all = |takes: fn(u8) -> bool| text.bytes().all(takes);
        match self {
            Self::Any => true,
            Self::Kind => {
                text.starts_with(|first: char| first.is_ascii_lowercase())
                    && all(|byte| {
                        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'
                    })
            }
            Self::PrintableAscii => all(|byte| byte == b' ' || byte.is_ascii_graphic()),
            Self::VisibleAscii => all(|byte| byte.is_ascii_graphic()),
            Self::Login => {
                text.starts_with(|first: char| first.is_ascii_alphanumeric())
                    && all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            }
            Self::Repository => text.split_once('/').is_some_and(|(owner, name)| {
                ORGANIZATION.takes(owner)
                    && (1..=MAX_REPOSITORY_NAME_CHARS).contains(&name.len())
                    && name != "."
                    && name != ".."
                    && name
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte))
            }),
        }
    }
}

/// whether the core takes `token`, by the whole rule of its token store: white space
/// around it does not count. JSON Schema cannot express it.
pub(crate) fn takes_token(token: &str) -> bool {
    (1..=MAX_TOKEN_UTF16_UNITS).contains(&token.trim().encode_utf16().count())
}

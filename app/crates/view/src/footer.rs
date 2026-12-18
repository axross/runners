//! the footer: the GitHub request budget, where the configuration is and when it was migrated,
//! and that closing the window keeps Marshal running. What the image check found is the image
//! card's.

use serde::Serialize;

use crate::state::Context;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Footer {
    /// the GitHub request budget, none while the window shows no GitHub status.
    pub github: Vec<String>,
    pub configuration: String,
    pub note: String,
}

/// where the configuration is, and when it was migrated from `config.json` by this
/// agent.
fn configuration_line(context: &Context<'_>) -> String {
    let mut line = format!("Configuration: {}", context.configuration_path);
    let migrated = context
        .snapshot
        .and_then(|snapshot| snapshot.configuration.migration.as_ref())
        .filter(|migration| migration.state == "migrated");
    if let Some(migration) = migrated {
        let when = migration.at.map_or_else(String::new, |at| {
            format!(" {}", context.input.clock.when_with_day(at))
        });
        line.push_str(&format!(
            ", migrated from config.json{when}; config.json is no longer read"
        ));
    }
    line
}

pub fn footer(context: &Context<'_>) -> Footer {
    Footer {
        github: crate::github::footer_lines(context),
        configuration: configuration_line(context),
        note: context.input.words.close_note.to_string(),
    }
}

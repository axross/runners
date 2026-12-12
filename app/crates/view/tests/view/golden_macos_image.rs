//! the golden macOS VM's build age and its not-used entry, as the Mac's footer draws
//! them: one warning from 7 days of build age, and nothing else new.

use crate::support::{load_json, now, patched};
use marshal_cli::agent::snapshot::Snapshot;
use marshal_view::{Connection, Input, MACOS, build};
use serde_json::{Value, json};

/// the `running` fixture with the golden macOS VM after its Linux image, as the agent
/// sends it, with `extra_lines` after the fixture's lines and `warnings`.
fn with_golden_macos_vm(extra_lines: Value, warnings: Value) -> Snapshot {
    patched("running", |value| {
        let mut image = load_json("images/golden_macos_vm");
        let lines = image["lines"].as_array_mut().unwrap();
        lines.extend(extra_lines.as_array().unwrap().iter().cloned());
        image["warnings"] = warnings;
        value["images"].as_array_mut().unwrap().push(image);
    })
}

fn footer_of(snapshot: &Snapshot) -> (Vec<String>, Vec<String>) {
    let view = build(&Input::new(Connection::Connected, Some(snapshot), now()).words(MACOS));
    let footer = view.window.footer;
    (footer.image_lines, footer.warnings)
}

const OLD: &str = "Warning: the golden macOS VM is 7 days old and should be rebuilt.";

#[test]
fn from_7_days_of_build_age_the_footer_adds_one_warning_and_under_7_nothing() {
    let (baseline_lines, baseline) = footer_of(&with_golden_macos_vm(json!([]), json!([])));
    let built = |days: u64| json!([{"name": "image-built", "value": format!("{days} days ago")}]);

    let (lines, warnings) = footer_of(&with_golden_macos_vm(built(6), json!([])));
    assert_eq!(warnings, baseline);
    assert_eq!(lines, baseline_lines);

    let old = json!([{"code": "image_old", "days": 7}]);
    let (lines, warnings) = footer_of(&with_golden_macos_vm(built(7), old));
    assert_eq!(lines, baseline_lines);
    let new: Vec<_> = warnings
        .iter()
        .filter(|text| !baseline.contains(text))
        .collect();
    assert_eq!(new, [OLD]);
    assert_eq!(warnings.len(), baseline.len() + 1);
}

#[test]
fn the_build_age_line_adds_nothing_to_the_golden_vm_image_line() {
    let (baseline, _) = footer_of(&with_golden_macos_vm(json!([]), json!([])));
    for value in ["0 days ago", "3 days ago", "unknown"] {
        let lines = json!([{"name": "image-built", "value": value}]);
        let (image_lines, _) = footer_of(&with_golden_macos_vm(lines, json!([])));
        assert_eq!(image_lines, baseline, "{value}");
    }
}

#[test]
fn a_golden_macos_vm_that_is_not_used_adds_no_image_line_and_no_warning() {
    let without = patched("running", |_| {});
    let with = patched("running", |value| {
        value["images"].as_array_mut().unwrap().push(json!({
            "name": "golden macOS VM",
            "lines": [{"name": "golden-vm-version", "value": "not used, no macOS pool"}],
            "warnings": []
        }));
    });
    assert_eq!(footer_of(&with), footer_of(&without));
}

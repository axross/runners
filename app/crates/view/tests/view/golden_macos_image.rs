//! the golden macOS VM's build age and its not-used entry, as the Mac's image card and the
//! region's image items draw them: one item from 7 days of build age, and nothing else new.

use crate::support::{image_item_lines, list, load_json, now, patched};
use marshal_cli::agent::snapshot::Snapshot;
use marshal_view::{Connection, ImageBlock, ImageState, Input, MACOS, View, build};
use serde_json::{Value, json};

/// the `running` fixture with the golden macOS VM after its Linux image, as the agent
/// sends it, with `extra_lines` after the fixture's lines and `warnings`.
fn with_golden_entry(extra_lines: Value, warnings: Value) -> Snapshot {
    patched("running", |value| {
        let mut image = load_json("images/golden_macos_vm");
        let lines = image["lines"].as_array_mut().unwrap();
        lines.extend(extra_lines.as_array().unwrap().iter().cloned());
        image["warnings"] = warnings;
        value["images"].as_array_mut().unwrap().push(image);
    })
}

fn view_of(snapshot: &Snapshot) -> View {
    build(&Input::new(Connection::Connected, Some(snapshot), now()).words(MACOS))
}

/// the golden macOS VM's block of the image card.
fn block_of(view: &View) -> ImageBlock {
    list(view)
        .image_card
        .images
        .iter()
        .find(|block| block.label == "Golden macOS VM")
        .expect("the card draws the golden macOS VM")
        .clone()
}

/// the value of a row of a block.
fn row<'a>(block: &'a ImageBlock, term: &str) -> Option<&'a str> {
    block
        .rows
        .iter()
        .find(|row| row.term == term)
        .map(|row| row.value.as_str())
}

const OLD: &str = "The golden macOS VM is 7 days old and should be rebuilt.";
const STEP: &str =
    "It still runs jobs. To build it again, stop the runners, then choose Build Image.";

#[test]
fn from_7_days_of_build_age_the_region_adds_one_item_and_under_7_nothing() {
    let baseline = image_item_lines(&view_of(&with_golden_entry(json!([]), json!([]))));
    let built = |days: u64| json!([{"name": "image-built", "value": format!("{days} days ago")}]);

    let warnings = image_item_lines(&view_of(&with_golden_entry(built(6), json!([]))));
    assert_eq!(warnings, baseline);

    let old = json!([{"code": "image_old", "days": 7}]);
    let warnings = image_item_lines(&view_of(&with_golden_entry(built(7), old)));
    let new: Vec<_> = warnings
        .iter()
        .filter(|item| !baseline.contains(item))
        .collect();
    assert_eq!(
        new,
        [&(
            "The golden macOS VM is out of date".to_string(),
            vec![OLD.to_string(), STEP.to_string()]
        )]
    );
    assert_eq!(warnings.len(), baseline.len() + 1);
}

#[test]
fn the_build_age_line_is_the_golden_macos_vms_built_row_and_adds_no_row_to_the_card() {
    let rows_of = |block: &ImageBlock| block.rows.iter().map(|row| row.term).collect::<Vec<_>>();
    let baseline = block_of(&view_of(&with_golden_entry(json!([]), json!([]))));
    for (value, built) in [
        ("0 days ago", "today"),
        ("3 days ago", "3 days ago"),
        ("unknown", "unknown"),
    ] {
        let lines = json!([{"name": "image-built", "value": value}]);
        let block = block_of(&view_of(&with_golden_entry(lines, json!([]))));
        assert_eq!(row(&block, "Built"), Some(built), "{value}");
        assert_eq!(rows_of(&block), rows_of(&baseline), "{value}");
    }
}

#[test]
fn a_golden_macos_vm_that_is_not_used_is_a_not_used_block_and_no_item() {
    let without = patched("running", |_| {});
    let with = patched("running", |value| {
        value["images"].as_array_mut().unwrap().push(json!({
            "name": "golden macOS VM",
            "lines": [{"name": "golden-vm-version", "value": "not used, no macOS pool"}],
            "warnings": []
        }));
    });
    assert_eq!(
        image_item_lines(&view_of(&with)),
        image_item_lines(&view_of(&without))
    );
    let block = block_of(&view_of(&with));
    assert_eq!(block.state, ImageState::NotUsed);
    assert_eq!(row(&block, "Use"), Some("No pool runs on macOS."));
}

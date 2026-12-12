//! what `status` and the agent's snapshot say about the golden macOS VM: its name,
//! golden VM version, build age and runner, the pinned base's publication, and the
//! warnings about its own, its runner's and the base's ages; see
//! `docs/marshal-cli/macos-pools.md`.

use std::time::SystemTime;

use crate::macos::name::{GOLDEN_MACOS_VM_VERSION, GoldenMacosName};
use crate::runtime::name::parse_stamp;

use super::check::{FIRST_WARNING_DAYS as IMAGE_FIRST_WARNING_DAYS, age_days, date_seconds};
use super::macos_base::{
    FIRST_WARNING_DAYS as BASE_FIRST_WARNING_DAYS, MacosBase, base_age_days, base_age_warnings,
};
use super::runner::release;

/// the name the snapshot's image list gives the golden macOS VM.
pub const IMAGE_NAME: &str = "golden macOS VM";

const RUNNER_FIRST_WARNING_DAYS: u64 = 7;

const RUNNER_SECOND_WARNING_DAYS: u64 = 21;

/// a warning about the golden macOS VM, as data the snapshot carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MacosFreshness {
    /// the golden macOS VM was built this many days ago, 7 or more: it should be
    /// rebuilt. It has no packages finding, so the finding stays this one from 21 days.
    ImageOld { days: u64 },
    /// its runner, this version, was released this many days ago, from 7 up to but not
    /// including 21: a newer runner may exist.
    RunnerMayBeNewer { version: String, days: u64 },
    /// its runner, this version, was released this many days ago, 21 or more: the
    /// runner never updates itself.
    RunnerOld { version: String, days: u64 },
    /// the runner record holds no release date for its runner's version.
    RunnerAgeUnknown,
    /// the pinned base was published this many days ago, 30 or more.
    BaseOld { days: u64 },
}

/// the warnings about `golden`, the newest golden macOS VM's name, and `base`, as of
/// `now`; a missing golden VM has only the base's.
#[must_use]
pub fn findings(golden: Option<&str>, base: &MacosBase, now: SystemTime) -> Vec<MacosFreshness> {
    let mut findings = Vec::new();
    if let Some(days) = build_age_days(golden, now).filter(|days| *days >= IMAGE_FIRST_WARNING_DAYS)
    {
        findings.push(MacosFreshness::ImageOld { days });
    }
    if let Some(parsed) = golden.and_then(GoldenMacosName::parse) {
        let version = parsed.runner_version().to_string();
        match runner_released(&parsed).map(|released| age_days(now, released)) {
            None => findings.push(MacosFreshness::RunnerAgeUnknown),
            Some(days) if days >= RUNNER_SECOND_WARNING_DAYS => {
                findings.push(MacosFreshness::RunnerOld { version, days });
            }
            Some(days) if days >= RUNNER_FIRST_WARNING_DAYS => {
                findings.push(MacosFreshness::RunnerMayBeNewer { version, days });
            }
            Some(_) => {}
        }
    }
    if let Some(days) = base_age_days(base, now).filter(|days| *days >= BASE_FIRST_WARNING_DAYS) {
        findings.push(MacosFreshness::BaseOld { days });
    }
    findings
}

/// whole days from the build time that `golden`'s name records, to the second, to
/// `now`, rounded down as the Linux golden VM's build age is; `None` for a missing
/// golden VM or a name without a readable build time.
fn build_age_days(golden: Option<&str>, now: SystemTime) -> Option<u64> {
    let built = parse_stamp(GoldenMacosName::parse(golden?)?.built())? / 1000;
    Some(age_days(now, built))
}

/// the value of the snapshot's `image-built` line, in the words of the Linux golden
/// VM's: `<n> days ago`, or `unknown`.
fn image_built(golden: Option<&str>, now: SystemTime) -> String {
    build_age_days(golden, now)
        .map_or_else(|| "unknown".to_string(), |days| format!("{days} days ago"))
}

/// the lines that describe the golden macOS VM, under the snapshot's names: `name`,
/// `golden-vm-version`, `image-built`, `runner-version` and `base-published`.
#[must_use]
pub fn lines(
    golden: Option<&str>,
    base: &MacosBase,
    now: SystemTime,
) -> Vec<(&'static str, String)> {
    let parsed = golden.and_then(GoldenMacosName::parse);
    let version = parsed.as_ref().map_or_else(
        || "missing".to_string(),
        |parsed| {
            if parsed.version() == GOLDEN_MACOS_VM_VERSION {
                GOLDEN_MACOS_VM_VERSION.to_string()
            } else {
                format!(
                    "mismatch (golden VM version {}, CLI {GOLDEN_MACOS_VM_VERSION})",
                    parsed.version()
                )
            }
        },
    );
    let runner = parsed.as_ref().map_or_else(
        || "missing".to_string(),
        |parsed| match runner_released(parsed) {
            Some(released) => format!(
                "{}, released {} days ago",
                parsed.runner_version(),
                age_days(now, released)
            ),
            None => format!("{}, released unknown", parsed.runner_version()),
        },
    );
    let published = base_age_days(base, now).map_or_else(
        || base.published.to_string(),
        |days| format!("{}, {days} days ago", base.published),
    );
    vec![
        ("name", golden.unwrap_or("missing").to_string()),
        ("golden-vm-version", version),
        ("image-built", image_built(golden, now)),
        ("runner-version", runner),
        ("base-published", published),
    ]
}

/// the `status` fields of the golden macOS VM: its lines, then one `warning` per
/// finding.
#[must_use]
pub fn status_fields(
    golden: Option<&str>,
    base: &MacosBase,
    now: SystemTime,
) -> Vec<(&'static str, String)> {
    let mut fields: Vec<_> = lines(golden, base, now)
        .into_iter()
        .filter_map(|(name, value)| Some((status_name(name)?, value)))
        .collect();
    for finding in findings(golden, base, now) {
        match finding {
            MacosFreshness::ImageOld { days } => fields.push((
                "warning",
                format!("the golden macOS VM is {days} days old and should be rebuilt"),
            )),
            MacosFreshness::RunnerMayBeNewer { version, days } => fields.push((
                "warning",
                format!(
                    "the golden macOS VM's runner {version} was released {days} days ago, and a \
                     newer runner may exist"
                ),
            )),
            MacosFreshness::RunnerOld { version, days } => fields.push((
                "warning",
                format!(
                    "the golden macOS VM's runner {version} was released {days} days ago and \
                     never updates itself; update the CLI to get a newer runner, then rebuild \
                     the golden macOS VM before GitHub stops sending jobs to this version"
                ),
            )),
            MacosFreshness::RunnerAgeUnknown => fields.push((
                "warning",
                "the golden macOS VM's runner has no release date in this CLI, so its age is unknown"
                    .to_string(),
            )),
            MacosFreshness::BaseOld { .. } => {
                fields.extend(base_age_warnings(base, now).into_iter().map(|text| ("warning", text)));
            }
        }
    }
    fields
}

/// the `status` field of a snapshot line; `status` shows no line for the build age.
fn status_name(line: &str) -> Option<&'static str> {
    match line {
        "name" => Some("golden-macos-vm"),
        "golden-vm-version" => Some("golden-macos-vm-version"),
        "runner-version" => Some("golden-macos-runner"),
        "base-published" => Some("macos-base-published"),
        _ => None,
    }
}

/// when the runner the golden VM's name records was released, in Unix seconds.
fn runner_released(parsed: &GoldenMacosName) -> Option<u64> {
    date_seconds(release(parsed.runner_version())?.released)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::*;

    const DAY: u64 = 86_400;
    const BASE: MacosBase = MacosBase {
        digest: "sha256:0",
        macos_version: "26.6.2",
        published: "2026-01-01",
        retired: &[],
    };

    fn day(text: &str, extra_days: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(date_seconds(text).unwrap() + extra_days * DAY)
    }

    /// the name of a golden macOS VM of runner 2.337.0 built at `time`, so its own age
    /// is none and its warnings are its runner's and its base's.
    fn built_at(time: SystemTime) -> String {
        GoldenMacosName::at(1, "2.337.0", time).unwrap().to_string()
    }

    #[test]
    fn each_age_warns_from_its_first_threshold_inclusive_with_its_days_and_version() {
        let released = release("2.337.0").unwrap().released;
        let base = MacosBase {
            published: released,
            ..BASE
        };
        let version = || "2.337.0".to_string();
        let at = |days| {
            let now = day(released, days);
            findings(Some(&built_at(now)), &base, now)
        };
        assert_eq!(at(6), []);
        assert_eq!(
            at(7),
            [MacosFreshness::RunnerMayBeNewer {
                version: version(),
                days: 7
            }]
        );
        assert_eq!(
            at(20),
            [MacosFreshness::RunnerMayBeNewer {
                version: version(),
                days: 20
            }]
        );
        assert_eq!(
            at(21),
            [MacosFreshness::RunnerOld {
                version: version(),
                days: 21
            }]
        );
        assert_eq!(
            at(30),
            [
                MacosFreshness::RunnerOld {
                    version: version(),
                    days: 30
                },
                MacosFreshness::BaseOld { days: 30 }
            ]
        );
    }

    #[test]
    fn a_runner_the_record_does_not_hold_has_an_unknown_age_and_a_missing_vm_only_the_base() {
        let golden = "marshal-golden-macos-g1-r9.9.9-20260101000000";
        let now = day(BASE.published, 1);
        assert_eq!(
            findings(Some(golden), &BASE, now),
            [MacosFreshness::RunnerAgeUnknown]
        );
        assert_eq!(
            lines(Some(golden), &BASE, now)[3].1,
            "9.9.9, released unknown"
        );
        assert_eq!(
            findings(None, &BASE, day(BASE.published, 60)),
            [MacosFreshness::BaseOld { days: 60 }]
        );
        let missing = lines(None, &BASE, now);
        assert_eq!(
            missing,
            [
                ("name", "missing".to_string()),
                ("golden-vm-version", "missing".to_string()),
                ("image-built", "unknown".to_string()),
                ("runner-version", "missing".to_string()),
                ("base-published", "2026-01-01, 1 days ago".to_string()),
            ]
        );
    }

    #[test]
    fn status_strengthens_each_warning_at_its_second_threshold_inclusive() {
        let released = release("2.337.0").unwrap().released;
        let base = MacosBase {
            published: released,
            ..BASE
        };
        let warnings = |days| -> Vec<String> {
            let now = day(released, days);
            status_fields(Some(&built_at(now)), &base, now)
                .into_iter()
                .filter(|(field, _)| *field == "warning")
                .map(|(_, text)| text)
                .collect()
        };
        assert!(warnings(6).is_empty());
        assert_eq!(
            warnings(20)[0],
            "the golden macOS VM's runner 2.337.0 was released 20 days ago, and a newer runner \
             may exist"
        );
        assert_eq!(
            warnings(21)[0],
            "the golden macOS VM's runner 2.337.0 was released 21 days ago and never updates \
             itself; update the CLI to get a newer runner, then rebuild the golden macOS VM \
             before GitHub stops sending jobs to this version"
        );
        let base_warning = |days| warnings(days).last().unwrap().clone();
        assert!(!base_warning(59).contains("far behind"));
        assert!(base_warning(60).contains("far behind"));
    }

    const BUILT_GOLDEN: &str = "marshal-golden-macos-g1-r2.337.0-20260101000000";

    fn built_days_ago(days: u64) -> SystemTime {
        day("2026-01-01", days)
    }

    #[test]
    fn the_build_age_counts_whole_days_from_the_names_build_time() {
        assert_eq!(
            image_built(Some(BUILT_GOLDEN), built_days_ago(3)),
            "3 days ago"
        );
        // the second before the next day is still the first day's age
        let late = built_days_ago(3) + Duration::from_secs(DAY - 1);
        assert_eq!(image_built(Some(BUILT_GOLDEN), late), "3 days ago");
    }

    #[test]
    fn a_golden_vm_is_0_days_old_through_its_first_24_hours() {
        assert_eq!(
            image_built(Some(BUILT_GOLDEN), built_days_ago(0)),
            "0 days ago"
        );
        let late = built_days_ago(0) + Duration::from_secs(DAY - 1);
        assert_eq!(image_built(Some(BUILT_GOLDEN), late), "0 days ago");
    }

    #[test]
    fn a_missing_golden_vm_has_an_unknown_build_age() {
        assert_eq!(image_built(None, built_days_ago(3)), "unknown");
    }

    #[test]
    fn a_name_without_a_readable_build_time_has_an_unknown_build_age() {
        // month 13: the name parses, its stamp does not
        let golden = "marshal-golden-macos-g1-r2.337.0-20261301000000";
        assert!(GoldenMacosName::parse(golden).is_some());
        assert_eq!(image_built(Some(golden), built_days_ago(3)), "unknown");
        assert_eq!(
            findings(Some(golden), &BASE, built_days_ago(30))
                .iter()
                .filter(|finding| matches!(finding, MacosFreshness::ImageOld { .. }))
                .count(),
            0
        );
    }

    /// built at 23:00 on 2026-01-01, so a calendar-date count and a 24-hour count differ.
    const BUILT_AT_23: &str = "marshal-golden-macos-g1-r2.337.0-20260101230000";

    fn after_23h_build(seconds: u64) -> SystemTime {
        built_days_ago(0) + Duration::from_secs(23 * 3600 + seconds)
    }

    #[test]
    fn a_day_is_24_hours_from_the_build_second_not_a_calendar_date() {
        // 01:00 the next calendar day is 2 hours after the build
        assert_eq!(
            image_built(
                Some(BUILT_AT_23),
                built_days_ago(1) + Duration::from_secs(3600)
            ),
            "0 days ago"
        );
        assert_eq!(
            image_built(Some(BUILT_AT_23), after_23h_build(DAY - 1)),
            "0 days ago"
        );
        assert_eq!(
            image_built(Some(BUILT_AT_23), after_23h_build(DAY)),
            "1 days ago"
        );
    }

    #[test]
    fn the_age_finding_is_counted_from_the_build_second_to_the_second() {
        let old = |seconds| {
            findings(Some(BUILT_AT_23), &BASE, after_23h_build(seconds))
                .into_iter()
                .filter(|finding| matches!(finding, MacosFreshness::ImageOld { .. }))
                .collect::<Vec<_>>()
        };
        assert_eq!(old(7 * DAY - 1), []);
        assert_eq!(old(7 * DAY), [MacosFreshness::ImageOld { days: 7 }]);
    }

    /// the golden VM's own age finding `days` after its build, as the only finding
    /// the age of the VM itself gives; its runner's and base's are not counted.
    fn image_old_after(days: u64) -> Vec<MacosFreshness> {
        let base = MacosBase {
            published: "2030-01-01",
            ..BASE
        };
        findings(Some(BUILT_GOLDEN), &base, built_days_ago(days))
            .into_iter()
            .filter(|finding| matches!(finding, MacosFreshness::ImageOld { .. }))
            .collect()
    }

    #[test]
    fn the_golden_vm_is_old_from_7_days_and_stays_that_finding_past_21() {
        assert_eq!(image_old_after(6), []);
        for days in [7, 20, 21, 90] {
            assert_eq!(image_old_after(days), [MacosFreshness::ImageOld { days }]);
        }
    }

    #[test]
    fn status_words_the_age_as_for_the_linux_golden_vm_and_adds_no_line() {
        let now = built_days_ago(7);
        let fields = status_fields(Some(BUILT_GOLDEN), &BASE, now);
        assert!(fields.contains(&(
            "warning",
            "the golden macOS VM is 7 days old and should be rebuilt".to_string()
        )));
        let names: Vec<_> = fields
            .iter()
            .filter(|(field, _)| *field != "warning")
            .map(|(field, _)| *field)
            .collect();
        assert_eq!(
            names,
            [
                "golden-macos-vm",
                "golden-macos-vm-version",
                "golden-macos-runner",
                "macos-base-published"
            ]
        );
    }

    #[test]
    fn a_golden_vm_of_another_version_shows_both_versions() {
        let golden = "marshal-golden-macos-g7-r2.337.0-20260101000000";
        let shown = &lines(Some(golden), &BASE, day(BASE.published, 0))[1].1;
        assert_eq!(
            shown,
            &format!("mismatch (golden VM version 7, CLI {GOLDEN_MACOS_VM_VERSION})")
        );
    }
}

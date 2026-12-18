//! the items about the images: one for each image the snapshot lists that does not match
//! Marshal, is out of date or may be, and one after a stopped build for what it may have
//! replaced. Each warning the agent gives an image is a sentence of its item.
//!
//! An image that a build is on has no item: the building state message stands in for it. Any
//! other state, a failed build included, is judged by the image's check and warnings. An item
//! links to the image card, and says its step in words: the header's Build Image is where it
//! is done.

use marshal_cli::agent::snapshot::{GoldenVmBuild, ImageInfo, ImageWarning, WarningKind};
use marshal_cli::image::macos_golden::IMAGE_NAME;

use crate::banner::{Banner, BannerKind, Tone, banner, built_just_before_the_stop, spoken};
use crate::images::{IMAGE_CARD, ImageState, Kind, LatestBuild, Mismatch, checked_state, value};
use crate::state::{Context, Resident, agent_state};
use crate::text::{capitalised, plain};
use crate::view::{MessageLink, Tab};

const SHOW_THE_IMAGE: &str = "Show the image";

/// the step of an image that is out of date, while the runners run.
const STEP_OUT_OF_DATE_RUNNING: &str =
    "It still runs jobs. To build it again, stop the runners, then choose Build Image.";

/// the step of an image that does not match, while the runners run.
const STEP_MISMATCH_RUNNING: &str = "Stop the runners, then choose Build Image.";

/// the step while the runners are stopped, or a build is on another image.
const STEP_STOPPED: &str = "Choose Build Image to build it again.";

/// what an item calls the image it is about.
struct Subject {
    /// how a heading starts: "The runner image", or the name of an image this reader does
    /// not know.
    heading: String,
    /// what a sentence calls it: "image", "golden VM" or "golden macOS VM", or its name. It
    /// also tells one image's item from another's for the live region.
    sentence: String,
}

impl Subject {
    /// the first image, and the golden macOS VM wherever it is, go by their kind's words; any
    /// other image goes by its name.
    fn of(index: usize, kind: Kind, image: &ImageInfo) -> Self {
        let name = plain(&image.name);
        if index == 0 || kind == Kind::GoldenMacosVm || name.is_empty() {
            Self {
                heading: kind.heading_subject().to_string(),
                sentence: kind.subject().to_string(),
            }
        } else {
            Self {
                heading: name.clone(),
                sentence: name,
            }
        }
    }
}

fn days(warning: &ImageWarning) -> String {
    warning
        .days
        .map_or_else(|| "some".to_string(), |days| days.to_string())
}

fn version(warning: &ImageWarning) -> String {
    warning.version.as_deref().map_or_else(
        || "the runner".to_string(),
        |version| format!("runner {}", plain(version)),
    )
}

/// a freshness warning as a sentence of an item, in words that name no command; `image` is
/// what the warning is about. A warning code this reader does not know says nothing.
fn sentence(kind: &WarningKind, warning: &ImageWarning, image: &str) -> Option<String> {
    let text = match kind {
        WarningKind::NotBuiltByMarshal => {
            format!("the {image} was not built by Marshal, so its build age is unknown.")
        }
        WarningKind::PackagesOld => format!(
            "the {image}'s operating-system packages are {} days old; build the {image} again.",
            days(warning)
        ),
        WarningKind::ImageOld => format!(
            "the {image} is {} days old and should be rebuilt.",
            days(warning)
        ),
        WarningKind::RunnerOld => format!(
            "{} was released {} days ago and never updates itself; update Marshal to get a newer runner, then build the {image} again before GitHub stops sending jobs to it.",
            version(warning),
            days(warning)
        ),
        WarningKind::RunnerMayBeNewer => format!(
            "{} was released {} days ago, and a newer runner may exist.",
            version(warning),
            days(warning)
        ),
        WarningKind::RunnerAgeUnknown => {
            format!("the {image}'s runner has no known release date, so its age is unknown.")
        }
        WarningKind::BaseOld => format!(
            "the {image}'s macOS base was published {} days ago; update Marshal to get a newer base, then build the {image} again.",
            days(warning)
        ),
        _ => return None,
    };
    Some(capitalised(&text))
}

/// what an image that does not match has and what Marshal needs, as the agent's verdict gives
/// them, or the verdict itself when this reader cannot take it apart.
fn mismatch_line(verdict: &str) -> String {
    let Mismatch { version, contract } = Mismatch::of(verdict);
    match (version, contract) {
        (Some(version), Some(contract)) => format!(
            "It has golden VM version {} and image contract {}, and Marshal needs golden VM version {} and image contract {}.",
            plain(version.have),
            plain(contract.have),
            plain(version.need),
            plain(contract.need)
        ),
        (None, Some(contract)) => format!(
            "It has image contract {}, and Marshal needs image contract {}.",
            plain(contract.have),
            plain(contract.need)
        ),
        (Some(version), None) => format!(
            "It has golden VM version {}, and Marshal needs version {}.",
            plain(version.have),
            plain(version.need)
        ),
        (None, None) => format!("Its check found: {}.", plain(verdict)),
    }
}

/// whether the agent was stopped, or a build ran, when it last said what it was doing, which
/// is what the step to build again follows: a lost contact and a quit say nothing of it.
fn runners_do_not_run(context: &Context<'_>) -> bool {
    let last;
    let resident = match (&context.resident, context.snapshot) {
        (Resident::LostContact { .. } | Resident::Quitting, Some(snapshot)) => {
            last = agent_state(snapshot);
            &last
        }
        (resident, _) => resident,
    };
    matches!(resident, Resident::Stopped(_) | Resident::Building { .. })
}

/// the link to the card's heading.
fn show_the_image() -> MessageLink {
    MessageLink::jump(SHOW_THE_IMAGE, Tab::Pools, IMAGE_CARD)
}

/// an item about the image `subject` names, headed "<subject> <heading>". The live region says
/// the heading and the first line, and tells the item from another of its kind by the image
/// alone, since the lines hold ages that grow every day. Its link says the same of the image,
/// so that two images' items do not share a link's key.
fn item(
    kind: BannerKind,
    tone: Tone,
    subject: &Subject,
    heading: &str,
    lines: Vec<String>,
) -> Banner {
    let heading = format!("{} {heading}", subject.heading);
    let announcement = spoken(&heading, lines.first().map_or("", String::as_str));
    let mut item = banner(kind, tone, &heading, lines, announcement);
    item.announce_key = Some(subject.sentence.clone());
    item.key = Some(subject.sentence.clone());
    item.link = Some(show_the_image());
    item
}

/// the item of the image at `index`, when its check or warnings call for one.
fn image_item(
    context: &Context<'_>,
    index: usize,
    kind: Kind,
    image: &ImageInfo,
) -> Option<Banner> {
    let state = checked_state(kind, image);
    if matches!(state, ImageState::NotBuilt | ImageState::NotUsed) {
        return None;
    }
    let subject = Subject::of(index, kind, image);
    let sentences: Vec<String> = image
        .known_warnings()
        .filter_map(|(each, warning)| sentence(&each, warning, &subject.sentence))
        .collect();
    let step = |running: &str| {
        if runners_do_not_run(context) {
            STEP_STOPPED
        } else {
            running
        }
        .to_string()
    };
    match state {
        ImageState::DoesNotMatch => {
            let verdict = value(&image.lines, kind.verdict_line()).unwrap_or_default();
            let lines = std::iter::once(mismatch_line(verdict))
                .chain(sentences)
                .chain([step(STEP_MISMATCH_RUNNING)])
                .collect();
            Some(item(
                BannerKind::ImageDoesNotMatch,
                Tone::Error,
                &subject,
                "does not match Marshal",
                lines,
            ))
        }
        ImageState::OutOfDate => {
            let lines = sentences
                .into_iter()
                .chain([step(STEP_OUT_OF_DATE_RUNNING)])
                .collect();
            Some(item(
                BannerKind::ImageOutOfDate,
                Tone::Warning,
                &subject,
                "is out of date",
                lines,
            ))
        }
        _ if !sentences.is_empty() => Some(item(
            BannerKind::ImageMayBeOutOfDate,
            Tone::Warning,
            &subject,
            "may be out of date",
            sentences,
        )),
        _ => None,
    }
}

/// the image items, one for each image the snapshot lists in its order, except the one a
/// build is on. A golden VM the build has finished is still judged by the check before it,
/// since the agent checks again only when the whole build succeeds.
fn image_items(context: &Context<'_>) -> Vec<Banner> {
    let Some(snapshot) = context.snapshot else {
        return Vec::new();
    };
    let build = LatestBuild::of(context);
    snapshot
        .images
        .iter()
        .enumerate()
        .filter_map(|(index, image)| {
            let kind = Kind::of(image, &context.input.words);
            let building = build.state_of(index, kind, image, true) == Some(ImageState::Building);
            if building {
                None
            } else {
                image_item(context, index, kind, image)
            }
        })
        .collect()
}

/// the golden VMs a stopped build was on, or all it covers when the agent says it was on none.
fn golden_vms_at_the_stop(golden_vms: &[GoldenVmBuild]) -> Vec<&GoldenVmBuild> {
    let stopped: Vec<_> = golden_vms
        .iter()
        .filter(|golden_vm| golden_vm.outcome == "cancelled")
        .collect();
    if stopped.is_empty() {
        golden_vms.iter().collect()
    } else {
        stopped
    }
}

/// what a stopped build may have replaced, and the pronoun that stands for it.
fn what_the_build_may_have_replaced(context: &Context<'_>) -> (String, &'static str) {
    let words = &context.input.words;
    let golden_vms = context
        .snapshot
        .and_then(|snapshot| snapshot.agent.build.as_ref())
        .map(|build| golden_vms_at_the_stop(&build.golden_vms))
        .unwrap_or_default();
    match golden_vms.as_slice() {
        [] => (
            context.image_name.as_deref().map_or_else(
                || format!("the {}", words.image),
                |name| format!("the {} {name}", words.image_short),
            ),
            "it",
        ),
        [only] if only.name == IMAGE_NAME => ("the golden macOS VM".to_string(), "it"),
        [only] => (format!("the golden VM {}", plain(&only.name)), "it"),
        _ => ("the golden VMs".to_string(), "them"),
    }
}

/// the item that follows a build the user stopped.
fn stopped_build(context: &Context<'_>) -> Option<Banner> {
    if !built_just_before_the_stop(context, "cancelled") {
        return None;
    }
    let (what, it) = what_the_build_may_have_replaced(context);
    let heading = "The build was stopped";
    let line = format!("Check {what}: a stopped build may already have replaced {it}.");
    let announcement = spoken(heading, &line);
    let mut item = banner(
        BannerKind::BuildStopped,
        Tone::Warning,
        heading,
        vec![line],
        announcement,
    );
    item.link = Some(show_the_image());
    Some(item)
}

/// the image items, then the stopped build's.
pub(crate) fn items(context: &Context<'_>) -> Vec<Banner> {
    let mut items = image_items(context);
    items.extend(stopped_build(context));
    items
}

// the messages region at its worst, for the render check: a state message and every kind of
// item the design draws at once, on each host. It is built here by hand, in the view's shape
// and with the settled headings, lines, actions and links of these messages; the listener
// items, the update items, the image items and the configuration's item are written as the
// view gives them, and a change that adds a kind writes its entry the same way. Imported by the
// render check, never run on its own.

import { TONE_WORDS } from "./checks.mjs";

// the destinations of the jump links, each the view's own. The one message with an action is the
// configuration's item, which is the view's own shape and action
const JUMPS = {
  "Show the image": { jump: { tab: "pools", target: "image-card" } },
  "Show the token": {
    jump: { tab: "tokens", target: "row:owner/app:primary" },
  },
  "Show Updates": { jump: { tab: "settings", target: "marshal:updates" } },
};

function message(
  kind,
  tone,
  heading,
  lines = [],
  { action, link, announcement = heading, key } = {},
) {
  return {
    kind,
    tone,
    tone_word: TONE_WORDS[tone],
    heading,
    lines,
    action: action
      ? {
          action: "reload_configuration",
          label: action,
          look: "tonal",
          available: true,
          reason: null,
          confirmation: null,
        }
      : null,
    link: link
      ? {
          label: link,
          opens: link === "Open Log Folder" ? "log_folder" : JUMPS[link],
        }
      : null,
    announcement,
    ...(key ? { key } : {}),
  };
}

const RUNNER_LINE =
  "Runner 2.330.0 was released 60 days ago and never updates itself; update Marshal to get a newer runner, then build the %IMAGE% again before GitHub stops sending jobs to it.";
const STEP = "Stop the runners, then choose Build Image.";

/**
 * the image item that does not match, in the words of a host's image: the view says the
 * heading and its first line together as the announcement
 */
const imageDoesNotMatch = (mac) => {
  const heading = mac
    ? "The golden VM does not match Marshal"
    : "The runner image does not match Marshal";
  const first = mac
    ? "It has golden VM version 0 and image contract 2, and Marshal needs golden VM version 1 and image contract 3."
    : "It has image contract 2, and Marshal needs image contract 3.";
  return message(
    "image_does_not_match",
    "error",
    heading,
    [
      first,
      mac
        ? "The golden VM's operating-system packages are 40 days old; build the golden VM again."
        : "The image's operating-system packages are 40 days old; build the image again.",
      RUNNER_LINE.replace("%IMAGE%", mac ? "golden VM" : "image"),
      STEP,
    ],
    {
      link: "Show the image",
      announcement: `${heading}. ${first}`,
      key: mac ? "golden VM" : "image",
    },
  );
};

const container = (mac) =>
  message(
    "container_left",
    "warning",
    mac ? "A VM could not be removed" : "Some containers could not be removed",
    mac
      ? [
          "marshal-job-app-1-20261104033907412 remains; the next start removes it. The log in ~/Library/Logs/marshal/ says why.",
          "marshal-job-old-1-20261104033907555 is from a pool no longer configured, so Marshal does not delete it; macOS Runner Host says how to delete it.",
        ]
      : [
          "app-1-20261104033907412 and site-2-20261104033907555 remain; the next start removes them. The log in %LOCALAPPDATA%\\marshal\\logs\\ says why.",
        ],
    { link: "Open Log Folder" },
  );

// a listener's card says its item in the live region, so the item has no announcement
const listener = (name, line, link) =>
  message("not_listening", "warning", `${name} is not listening`, [line], {
    link: link ? "Show the token" : undefined,
    announcement: "",
    key: name,
  });

/**
 * the region at its worst on a host: the state message, then 12 items on Windows (2 errors,
 * 9 warnings and 2 notes with the state message) and 14 on the Mac (2 errors, 11 warnings and
 * 2 notes).
 */
export function worstCaseRegion(profile) {
  const mac = profile === "axmc";
  const items = [
    imageDoesNotMatch(mac),
    container(mac),
    message("truncated", "warning", "Part of the list is left out", [
      "The agent's list was too large to send whole. Not shown: 12 runners, 1 pool and 3 configuration problems.",
    ]),
    message("github_paused", "warning", "GitHub checks paused until 04:05", [
      "0 of 5,000 requests left this hour. Runner states on this computer still update.",
    ]),
    listener(
      "ci-large",
      "GitHub refused its token. Replace it on Tokens.",
      true,
    ),
    listener(
      "ci-store",
      "The token store failed: needs_user · code 1312. Replace its token on Tokens.",
      true,
    ),
    listener(
      "ci-shared",
      "Another listener holds its scale set, for example Marshal on another computer.",
      false,
    ),
    ...(mac
      ? [
          listener(
            "ci-small",
            "GitHub rejected its scale set: the scale set is not found.",
            false,
          ),
          message(
            "image_may_be_out_of_date",
            "warning",
            "The golden macOS VM may be out of date",
            [
              "Runner 2.330.0 was released 60 days ago and never updates itself; update Marshal to get a newer runner, then build the golden macOS VM again before GitHub stops sending jobs to it.",
              "The golden macOS VM's macOS base was published 45 days ago; update Marshal to get a newer base, then build the golden macOS VM again.",
            ],
            {
              link: "Show the image",
              key: "golden macOS VM",
              announcement:
                "The golden macOS VM may be out of date. Runner 2.330.0 was released 60 days ago and never updates itself; update Marshal to get a newer runner, then build the golden macOS VM again before GitHub stops sending jobs to it.",
            },
          ),
        ]
      : []),
    message(
      "configuration_last_valid",
      "warning",
      "Marshal runs the configuration it read today 03:15",
      [
        "config.toml is not valid (pool[1].slots: must be an integer from 1 to 16). Fix the file, then choose Reload config.toml.",
      ],
      { action: "Reload config.toml" },
    ),
    message(
      "update_failed",
      "warning",
      mac
        ? "The update to 0.4.1 cannot install"
        : "The update to 0.4.1 did not install",
      mac
        ? [
            "Marshal cannot replace itself: /Applications/Marshal.app belongs to another user, so it cannot be replaced without a password.",
            "Nothing is downloaded or installed until you own Marshal.app and can change its folder, for example in ~/Applications, or until you install Marshal again from the disk image.",
          ]
        : [
            "Its download's signature did not verify.",
            "Marshal checks again at 04:15.",
          ],
      { link: "Show Updates" },
    ),
    message(
      "feed_missing",
      "warning",
      "The update feed has no entry for this computer",
      [
        "Marshal cannot update itself.",
        "This is a publishing error: report it at github.com/axross/runners/issues.",
      ],
      { link: "Show Updates" },
    ),
    message(
      "after_moved",
      "neutral",
      "The last agent ended because Marshal was moved",
      [
        "Marshal was moved, renamed or replaced while it ran, so its agent stopped every runner and ended. This copy started a new agent.",
      ],
    ),
    message(
      "github_oversize",
      "neutral",
      "GitHub's state cannot be shown for 3 runners: the agent's report is too large",
    ),
  ];
  return {
    heading: "Messages",
    count: mac
      ? "2 errors · 11 warnings · 2 notes"
      : "2 errors · 9 warnings · 2 notes",
    state: message(
      "every_runner_backs_off",
      "error",
      "Every runner is backing off",
      ["Each runner's reason is on its row below."],
    ),
    items,
  };
}

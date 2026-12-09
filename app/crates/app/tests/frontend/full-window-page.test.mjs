// the Open Log Folder link of the full-window message and of the list's banners, run with
// `mise run test:app-frontend`: it draws beside the message's one action, or alone, a click
// and Enter each ask the app to open the log folder with no arguments, and a failure is
// said in the live region, drawn in the header's notice line where the window has a header
// and nowhere on the full window, which has none. The page is loaded as it is, over a
// stand-in for the document and for the app's `invoke` and `listen`.

import assert from "node:assert/strict";
import test from "node:test";

import { Element, installDocument } from "./document.mjs";

const HEADING = "Marshal cannot reach its agent";
const REFUSED =
  "The log folder %LOCALAPPDATA%\\marshal\\logs\\ did not open: Access is denied. (os error 5)";

const NOT_STARTED = "The agent did not answer.";

let revision = 0;

/** a list view with a Start All button in its header, the given banners and no pools. */
function listShown(banners = []) {
  revision += 1;
  return {
    revision,
    announce: [],
    view: {
      window: {
        body: {
          kind: "list",
          header: {
            heading: "Stopped",
            line: "Stopped since today 03:45",
            controls: [
              {
                action: "start_all",
                label: "Start All",
                look: "solid",
                available: true,
                reason: null,
                confirmation: null,
              },
            ],
            tokens_chip: null,
            settings_chip: null,
            opens_on: "pools",
          },
          banners,
          pools: [],
          pools_note: null,
          stale: false,
          tokens: { intro: "Tokens.", rows: [] },
          settings: {
            intro: "Settings.",
            unavailable: null,
            reason_in_intro: false,
            groups: [],
            chip: null,
          },
        },
        footer: {
          github: [],
          image_lines: ["Runner image: not checked"],
          warnings: [],
          configuration: "Configuration: config.json",
          note: "A note.",
        },
      },
    },
  };
}

/** a full-window view; `link` is the message's Open Log Folder link, or none. */
function shown({ link, action = true }) {
  revision += 1;
  return {
    revision,
    announce: [],
    view: {
      window: {
        body: {
          kind: "full",
          heading: HEADING,
          lines: ["The log in the log folder says why."],
          action: action
            ? {
                action: "try_again",
                label: "Try Again",
                look: "solid",
                available: true,
                reason: null,
                confirmation: null,
              }
            : null,
          link: link ? { label: "Open Log Folder", opens: "log_folder" } : null,
          announcement: `${HEADING}. The log in the log folder says why.`,
        },
        footer: {
          github: [],
          image_lines: ["Runner image: not checked"],
          warnings: [],
          configuration: "Configuration: config.json",
          note: "A note.",
        },
      },
    },
  };
}

const { app, live } = Object.fromEntries(
  [...installDocument(["app", "live", "layer"])].map(([id, element]) => [
    id,
    element,
  ]),
);

const calls = [];
const handlers = new Map();
let refuse = false;
let refuseStart = false;

globalThis.window = {
  __TAURI__: {
    core: {
      invoke: (command, args) => {
        calls.push({ command, args });
        if (command === "read_view") {
          return Promise.resolve(shown({ link: true }));
        }
        if (command === "open_log_folder" && refuse) {
          return Promise.reject(REFUSED);
        }
        return command === "start_all" && refuseStart
          ? Promise.reject(NOT_STARTED)
          : Promise.resolve(null);
      },
    },
    event: {
      listen: (name, handler) => {
        handlers.set(name, handler);
        return Promise.resolve(() => {});
      },
    },
  },
};

await import("../../frontend/main.js");

async function settle() {
  for (let turn = 0; turn < 4; turn += 1) {
    await new Promise((resolve) => setTimeout(resolve, 0));
  }
}

function elements() {
  return [...app.descendants()];
}

/** the text an element shows, its children's included. */
function text(element) {
  return [element.textContent]
    .concat(
      element.children.map((child) =>
        child instanceof Element ? text(child) : child.text,
      ),
    )
    .join("");
}

function links() {
  return elements().filter(
    (element) => element.getAttribute("role") === "link",
  );
}

function enter() {
  let prevented = false;
  links()[0].dispatchEvent({
    type: "keydown",
    key: "Enter",
    preventDefault: () => {
      prevented = true;
    },
  });
  return () => prevented;
}

await settle();

test("the link draws beside Try Again, as a link that takes Tab and is named by its text", () => {
  const [link] = links();
  assert.equal(links().length, 1);
  assert.equal(link.textContent, "Open Log Folder");
  assert.equal(link.getAttribute("tabindex"), "0");
  assert.equal(link.getAttribute("aria-label"), null);
  assert.equal(link.getAttribute("data-key"), "link:log_folder");
  const beside = elements().find((element) => element.children.includes(link));
  const names = beside.children.map((child) => text(child));
  assert.deepEqual(names, ["Try Again", "Open Log Folder"]);
});

test("a click on the link asks the app to open the log folder, with no arguments", async () => {
  calls.length = 0;
  links()[0].dispatchEvent({ type: "click" });
  await settle();
  assert.deepEqual(calls, [{ command: "open_log_folder", args: {} }]);
});

test("Enter on the link does the same, and another key asks nothing", async () => {
  calls.length = 0;
  const prevented = enter();
  await settle();
  assert.deepEqual(calls, [{ command: "open_log_folder", args: {} }]);
  assert.ok(prevented());
  calls.length = 0;
  links()[0].dispatchEvent({ type: "keydown", key: " ", preventDefault() {} });
  await settle();
  assert.deepEqual(calls, []);
});

test("a failure is said in the live region, draws no notice, and keeps focus on the link", async () => {
  refuse = true;
  const [link] = links();
  link.focus();
  calls.length = 0;
  link.dispatchEvent({ type: "click" });
  await settle();
  assert.match(text(live), /did not open: Access is denied\. \(os error 5\)/);
  assert.doesNotMatch(text(app), /did not open/);
  assert.equal(elements().filter((el) => el.tag === "header").length, 0);
  assert.equal(links()[0], link, "the focused link is not drawn again");
  assert.equal(document.activeElement, link);
  refuse = false;
});

test("a full window without the link draws none", async () => {
  handlers.get("marshal:view")({ payload: shown({ link: false }) });
  await settle();
  assert.equal(links().length, 0);
  assert.match(text(app), /Try Again/);
  handlers.get("marshal:view")({
    payload: shown({ link: false, action: false }),
  });
  await settle();
  assert.equal(links().length, 0);
  assert.doesNotMatch(text(app), /Try Again/);
});

test("a link alone, with no action, still draws", async () => {
  handlers.get("marshal:view")({
    payload: shown({ link: true, action: false }),
  });
  await settle();
  assert.equal(links().length, 1);
  assert.equal(links()[0].textContent, "Open Log Folder");
});

function notices() {
  return elements().filter((element) => element.classList.contains("notice"));
}

test("a failure on the full window leaves no notice for the list that replaces it", async () => {
  handlers.get("marshal:view")({ payload: shown({ link: true }) });
  await settle();
  refuse = true;
  links()[0].dispatchEvent({ type: "click" });
  await settle();
  refuse = false;
  handlers.get("marshal:view")({ payload: listShown() });
  await settle();
  assert.equal(notices().length, 0);
  assert.doesNotMatch(text(app), /did not open/);
  assert.match(text(live), /did not open: Access is denied\. \(os error 5\)/);
});

test("a failure in the list window is drawn in its header and said in the live region", async () => {
  refuseStart = true;
  const [start] = elements().filter(
    (element) => element.getAttribute("data-key") === "start_all",
  );
  start.dispatchEvent({ type: "click" });
  await settle();
  refuseStart = false;
  assert.deepEqual(notices().map(text), [NOT_STARTED]);
  assert.match(text(live), /The agent did not answer\./);
});

/** a banner as the view sends it; `action` is a button's label, `link` whether it has the link. */
function banner(kind, { action = null, link }) {
  return {
    kind,
    tone: "error",
    heading: `Banner ${kind}`,
    lines: ["One line.", "The log in the log folder says why."],
    action: action
      ? {
          action: "build_image",
          label: action,
          look: "solid",
          available: true,
          reason: null,
          confirmation: null,
        }
      : null,
    link: link ? { label: "Open Log Folder", opens: "log_folder" } : null,
    announcement: `Banner ${kind}. One line.`,
  };
}

const BUILD_FAILED_LINK = "banner-link:build_failed:log_folder";
const RESTART_LIMIT_LINK = "banner-link:restart_limit:log_folder";

function link(key) {
  return links().find((element) => element.getAttribute("data-key") === key);
}

async function showBanners(...banners) {
  handlers.get("marshal:view")({ payload: listShown(banners) });
  await settle();
}

const WITH_BOTH = [
  banner("build_failed", { action: "Build Again", link: true }),
  banner("restart_limit", { link: true }),
];

test("a banner's link draws beside its action, or alone, each under a key of its own", async () => {
  await showBanners(...WITH_BOTH);
  assert.deepEqual(
    links().map((element) => element.getAttribute("data-key")),
    [BUILD_FAILED_LINK, RESTART_LIMIT_LINK],
  );
  for (const element of links()) {
    assert.equal(element.textContent, "Open Log Folder");
    assert.equal(element.getAttribute("tabindex"), "0");
    assert.equal(element.getAttribute("aria-label"), null);
  }
  const names = (key) =>
    elements()
      .find((element) => element.children.includes(link(key)))
      .children.map(text);
  assert.deepEqual(names(BUILD_FAILED_LINK), [
    "Build Again",
    "Open Log Folder",
  ]);
  assert.deepEqual(names(RESTART_LIMIT_LINK), ["Open Log Folder"]);
});

test("a click or Enter on a banner's link asks the app to open the log folder, with no arguments", async () => {
  for (const key of [BUILD_FAILED_LINK, RESTART_LIMIT_LINK]) {
    calls.length = 0;
    link(key).dispatchEvent({ type: "click" });
    await settle();
    assert.deepEqual(calls, [{ command: "open_log_folder", args: {} }]);
    calls.length = 0;
    link(key).dispatchEvent({
      type: "keydown",
      key: "Enter",
      preventDefault() {},
    });
    await settle();
    assert.deepEqual(calls, [{ command: "open_log_folder", args: {} }]);
  }
});

test("a failure on a banner's link is drawn in the header's notice, said, and keeps focus on the link", async () => {
  for (const key of [BUILD_FAILED_LINK, RESTART_LIMIT_LINK]) {
    await showBanners(...WITH_BOTH);
    refuse = true;
    link(key).focus();
    link(key).dispatchEvent({ type: "click" });
    await settle();
    refuse = false;
    assert.deepEqual(notices().map(text), [REFUSED]);
    assert.match(text(live), /did not open: Access is denied\. \(os error 5\)/);
    assert.equal(
      document.activeElement.getAttribute("data-key"),
      key,
      "focus returns to the pressed link after the redraw",
    );
    assert.equal(document.activeElement, link(key));
  }
});

test("a banner without the link draws none", async () => {
  await showBanners(
    banner("build_failed", { action: "Build Again", link: false }),
    banner("restart_limit", { link: false }),
  );
  assert.equal(links().length, 0);
  assert.match(text(app), /Build Again/);
});

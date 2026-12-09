// the full-window message's Open Log Folder link, run with `mise run test:app-frontend`:
// it draws beside the message's one action, a click and Enter each ask the app to open
// the log folder with no arguments, and a failure is said in the live region and drawn
// nowhere, since the full window has no header to carry a notice. The page is loaded as it
// is, over a stand-in for the document and for the app's `invoke` and `listen`.

import assert from "node:assert/strict";
import test from "node:test";

import { Element, installDocument } from "./document.mjs";

const HEADING = "Marshal cannot reach its agent";
const REFUSED =
  "The log folder %LOCALAPPDATA%\\marshal\\logs\\ did not open: Access is denied. (os error 5)";

let revision = 0;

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

globalThis.window = {
  __TAURI__: {
    core: {
      invoke: (command, args) => {
        calls.push({ command, args });
        if (command === "read_view") {
          return Promise.resolve(shown({ link: true }));
        }
        return command === "open_log_folder" && refuse
          ? Promise.reject(REFUSED)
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
  links()[0].focus();
  calls.length = 0;
  links()[0].dispatchEvent({ type: "click" });
  await settle();
  assert.match(text(live), /did not open: Access is denied\. \(os error 5\)/);
  assert.doesNotMatch(text(app), /did not open/);
  assert.equal(elements().filter((el) => el.tag === "header").length, 0);
  assert.equal(
    document.activeElement.getAttribute("data-key"),
    "link:log_folder",
  );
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

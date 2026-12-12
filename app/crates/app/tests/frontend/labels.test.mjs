// the labels line of an always-on pool's card, run with `mise run test:app-frontend`: the
// view's words drawn in place, each label kept whole, and no line for a card that has none.
// The page is loaded as it is, over a stand-in for the document and for the app's `invoke`
// and `listen`.

import assert from "node:assert/strict";
import test from "node:test";

import { Element, installDocument } from "./document.mjs";

const REPORTED = {
  lead: "Labels: ",
  items: ["self-hosted,", "linux,", "x64,", "axpc"],
};
const NOT_REPORTED = {
  lead: "Labels unavailable: the running agent does not report them.",
  items: [],
};

let revision = 0;

/** an always-on card, as the view hands it to the page; `extra` replaces its fields. */
function pool(name, extra = {}) {
  return {
    name,
    repository: `owner/${name}`,
    organization: null,
    runner_group: null,
    state: "Running",
    mark: null,
    count: "1 of 1 up",
    tags: [],
    from: null,
    line: "Running · 1 of 1 up",
    on_demand: null,
    note: null,
    pill: null,
    github_notes: [],
    runners: [],
    diagnostics: null,
    ...extra,
  };
}

function shown(pools) {
  revision += 1;
  return {
    revision,
    announce: [],
    view: {
      window: {
        body: {
          kind: "list",
          header: {
            heading: "Runners",
            line: "Running",
            controls: [],
            tokens_chip: null,
            settings_chip: null,
            opens_on: "pools",
          },
          banners: [],
          pools,
          pools_note: null,
          stale: false,
          tokens: { intro: "Tokens.", rows: [] },
          settings: {
            intro: "Settings.",
            unavailable: null,
            reason_in_intro: false,
            groups: [],
            marshal: { title: "Marshal", rows: [] },
            chip: null,
          },
        },
        footer: {
          github: [],
          image_lines: [],
          warnings: [],
          configuration: "Configuration: config.json",
          note: "A note.",
        },
      },
    },
  };
}

const POOLS = [
  pool("reported", { labels: REPORTED }),
  pool("grouped", {
    organization: "owner",
    runner_group: "ci",
    labels: REPORTED,
    note: "A note.",
  }),
  pool("silent", { labels: NOT_REPORTED }),
  pool("listener", {
    on_demand: { line: "On demand · axpc-ci-large · Listening", detail: null },
    labels: null,
  }),
  // a pool that still carries its old listener's block keeps its labels
  pool("both", {
    on_demand: { line: "On demand · axpc-ci · Stopped", detail: null },
    labels: REPORTED,
    note: "A note.",
  }),
  pool("empty", { labels: { lead: "Labels: ", items: ["none"] } }),
  pool("markup", {
    labels: { lead: "Labels: ", items: ["<img src=x onerror=alert(1)>"] },
  }),
  // a view built by hand carries no `labels` field at all
  pool("bare"),
];

const { app } = Object.fromEntries(
  [...installDocument(["app", "live", "layer"])].map(([id, element]) => [
    id,
    element,
  ]),
);

globalThis.window = {
  __TAURI__: {
    core: {
      invoke: (command) =>
        command === "read_view"
          ? Promise.resolve(shown(POOLS))
          : Promise.resolve(null),
    },
    event: { listen: () => Promise.resolve(() => {}) },
  },
};

await import("../../frontend/main.js");
for (let turn = 0; turn < 4; turn += 1) {
  await new Promise((resolve) => setTimeout(resolve, 0));
}

const elements = () => [...app.descendants()];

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

const cards = () =>
  elements().filter((element) => element.getAttribute("class") === "card");
const card = (name) =>
  cards().find(
    (element) =>
      element.querySelector("h2").getAttribute("data-key") === `pool:${name}`,
  );
const labelsLine = (name) => card(name).querySelector(".card-labels");

test("a card with reported labels lists them as text, in the agent's order", () => {
  assert.equal(
    text(labelsLine("reported")),
    "Labels: self-hosted, linux, x64, axpc",
  );
  assert.equal(labelsLine("reported").tag, "p");
});

test("a pool that reports an empty list says none", () => {
  assert.equal(text(labelsLine("empty")), "Labels: none");
});

test("'Labels: ' is in the low tone and the labels are not", () => {
  const [lead, ...rest] = labelsLine("reported").children;
  assert.equal(lead.getAttribute("class"), "low");
  assert.equal(lead.textContent, "Labels: ");
  assert.ok(
    rest
      .filter((child) => child instanceof Element)
      .every((child) => !child.classList.contains("low")),
  );
});

test("each label keeps its comma and is its own element, so the line breaks between labels", () => {
  const items = labelsLine("reported").querySelectorAll("[class=pool-label]");
  assert.deepEqual(
    items.map((item) => item.textContent),
    ["self-hosted,", "linux,", "x64,", "axpc"],
  );
});

test("an agent that does not report them gets the view's sentence, in the low tone", () => {
  const line = labelsLine("silent");
  assert.equal(
    text(line),
    "Labels unavailable: the running agent does not report them.",
  );
  assert.equal(line.querySelectorAll("[class=pool-label]").length, 0);
  assert.equal(line.children[0].getAttribute("class"), "low");
});

test("an on-demand card keeps its scale-set line and has no labels line", () => {
  assert.match(text(card("listener")), /On demand · axpc-ci-large · Listening/);
  assert.equal(labelsLine("listener"), null);
});

test("a view that carries no labels field draws no line", () => {
  assert.equal(labelsLine("bare"), null);
});

test("the line sits under the runner-group line and above the card's note", () => {
  const children = card("grouped").children;
  const at = (selector) =>
    children.findIndex(
      (child) =>
        child instanceof Element &&
        child.getAttribute("class")?.split(" ").includes(selector),
    );
  assert.ok(at("card-head") < at("card-line"));
  const group = children.findIndex(
    (child) =>
      child instanceof Element && /runner group ci admits/.test(text(child)),
  );
  assert.ok(group >= 0, "the runner-group line is drawn");
  assert.equal(children[group + 1], labelsLine("grouped"));
  assert.equal(children[group + 2].getAttribute("class"), "card-note");
});

test("a label from the agent is set as text, never as markup", () => {
  const [item] = labelsLine("markup").querySelectorAll("[class=pool-label]");
  assert.equal(item.textContent, "<img src=x onerror=alert(1)>");
  assert.equal(item.children.length, 0);
});

test("a card that still carries its old listener's line draws the labels after it and before the note", () => {
  const classes = card("both").children.map((child) =>
    child.getAttribute("class"),
  );
  assert.deepEqual(classes.slice(1), [
    "card-note",
    "caption card-line card-labels",
    "card-note",
  ]);
  assert.match(text(card("both").children[1]), /On demand · axpc-ci · Stopped/);
  assert.match(text(card("both").children[3]), /A note\./);
});

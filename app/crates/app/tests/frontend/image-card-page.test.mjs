// the image card and the jump to it, run with `mise run test:app-frontend`: the page draws the
// card the view gives as the last card of the Pools tab, with a block for each image, its rows
// in a term column, the leftovers, no warning and no button, and no image line in the footer.
// Show the image selects Pools and moves focus to the card's heading, the focus holds when the
// window is drawn again, two images' links keep a key each, and a target the view does not
// draw leaves focus where it was; the page is loaded as it is, over a stand-in for the document
// and for the app's `invoke` and `listen`.

import assert from "node:assert/strict";
import test from "node:test";

import { focusedKey, loadPage, text } from "./page.mjs";
import { banner, listView, regionOf } from "./view.mjs";

const KEY = "image-card";

function block(label, word, tone, rows) {
  return {
    label,
    state: word.toLowerCase().replaceAll(" ", "_"),
    word,
    tone,
    rows: rows.map(([term, value]) => ({ term, value })),
  };
}

const READY = block("Golden VM", "Ready", "neutral", [
  ["VM", "marshal-golden-g1-r2.338.2-20261102000000"],
  ["Built", "2 days ago"],
]);
const BASE = block("Golden macOS VM", "Out of date", "warning", [
  ["Built", "today"],
  ["macOS base", "published 2026-09-20, 45 days ago"],
]);
const MISMATCH = block("actions-runner:local", "Does not match", "error", [
  ["Contract", "2, and Marshal needs 3"],
]);
const BUILDING = block("actions-runner:local", "Building", "busy", [
  ["Started", "2026-11-03 03:43"],
  ["So far", "9 min 0 s"],
]);
const NOT_CHECKED = block("Image name not known", "Not checked", "neutral", []);

function cardOf({
  images = [READY],
  leftovers = null,
  note = null,
  key = KEY,
}) {
  return { title: "Golden VMs", key, images, leftovers, note };
}

/** an image item with the jump the view gives it, one for each image its `subject` names. */
function item(subject, key = subject) {
  return {
    ...banner("image_out_of_date", { tone: "warning" }),
    heading: `The ${subject} is out of date`,
    lines: ["It is 12 days old."],
    link: {
      label: "Show the image",
      opens: { jump: { tab: "pools", target: KEY } },
    },
    key,
  };
}

function viewOf({ subjects = ["golden VM"], ...card } = {}) {
  return listView({
    region: regionOf({
      count: `${subjects.length} warning`,
      items: subjects.map((subject) => item(subject)),
    }),
    imageCard: cardOf(card),
    footer: { github: ["GitHub requests: 4,210 of 5,000 left this hour"] },
  });
}

const { settle, show, elements, withKey, selectedTab, calls } = await loadPage(
  viewOf({
    images: [READY, BASE, MISMATCH, BUILDING, NOT_CHECKED],
    leftovers: {
      heading: "Leftover VMs",
      lines: [
        "app-1-20261104033907412: the next start removes it.",
        "old-1-20261103020000000: from a pool no longer configured; macOS Runner Host says how to delete it.",
      ],
    },
    note: "A golden VM's name comes from Marshal's version.",
  }),
);

const cardElement = () =>
  elements().find((element) =>
    element.getAttribute("class")?.split(" ").includes("image-card"),
  );

const classed = (root, name) =>
  [...root.descendants()].filter((element) =>
    element.getAttribute("class")?.split(" ").includes(name),
  );

const links = () =>
  elements().filter((element) => element.getAttribute("role") === "link");

const selectTab = (name) =>
  elements()
    .find((element) => element.getAttribute("data-tab") === name)
    .dispatchEvent({ type: "click" });

test("the card is the last card of the Pools tab, named by its heading, which holds the key", () => {
  const panel = elements().find(
    (element) => element.getAttribute("id") === "panel-pools",
  );
  const last = panel.children.filter((child) => child.tag).at(-1);
  assert.equal(last, cardElement());
  const heading = withKey(KEY);
  assert.equal(heading.tag, "h2");
  assert.equal(text(heading), "Golden VMs");
  assert.equal(heading.getAttribute("tabindex"), "-1");
  assert.equal(
    cardElement().getAttribute("aria-labelledby"),
    heading.getAttribute("id"),
  );
  assert.equal(
    elements().filter((element) => element.getAttribute("data-key") === KEY)
      .length,
    1,
  );
});

test("each image is a block, its label and state word at the head and its rows after", () => {
  const blocks = classed(cardElement(), "image-block");
  // five images, and the leftovers are a block of their own, not an image's
  assert.equal(blocks.length, 5);
  assert.equal(classed(cardElement(), "image-leftovers").length, 1);
  const heads = blocks.slice(0, 5).map((each) => ({
    label: text(each.find("h3")),
    word: text(classed(each, "card-state")[0]),
    group: each.getAttribute("role"),
  }));
  assert.deepEqual(heads, [
    { label: "Golden VM", word: "Ready", group: "group" },
    { label: "Golden macOS VM", word: "Out of date", group: "group" },
    { label: "actions-runner:local", word: "Does not match", group: "group" },
    { label: "actions-runner:local", word: "Building", group: "group" },
    { label: "Image name not known", word: "Not checked", group: "group" },
  ]);
  assert.equal(
    blocks[0].getAttribute("aria-labelledby"),
    blocks[0].find("h3").getAttribute("id"),
  );
  const terms = (each) =>
    classed(each, "image-row").map((row) => [
      text(row.find("dt")),
      text(row.find("dd")),
    ]);
  assert.deepEqual(terms(blocks[0]), [
    ["VM", "marshal-golden-g1-r2.338.2-20261102000000"],
    ["Built", "2 days ago"],
  ]);
  assert.deepEqual(terms(blocks[4]), []);
  assert.equal(blocks[4].find("dl"), null, "a block with no row draws no list");
});

test("a state word carries the mark of its tone, and a neutral one has none", () => {
  // the mark is the state word's first child element, and it is hidden from a screen reader,
  // which reads the word
  const marks = classed(cardElement(), "image-block")
    .slice(0, 5)
    .map((each) => {
      const mark = classed(each, "card-state")[0].children.find(
        (child) => child.tag,
      );
      return mark
        ? [
            mark.tag,
            mark.getAttribute("class"),
            mark.getAttribute("aria-hidden"),
          ]
        : null;
    });
  assert.deepEqual(marks, [
    null,
    ["svg", "mark", "true"],
    ["span", "flag", "true"],
    ["span", "mark", "true"],
    null,
  ]);
});

test("a date is kept in one piece, and no other part of a value is", () => {
  const dates = classed(cardElement(), "image-date").map(text);
  assert.deepEqual(dates, ["2026-09-20", "2026-11-03"]);
  const base = classed(cardElement(), "image-row").find(
    (row) => text(row.find("dt")) === "macOS base",
  );
  assert.equal(text(base.find("dd")), "published 2026-09-20, 45 days ago");
});

test("the leftovers list one line each under their heading, and the note stands under the title", () => {
  const leftovers = classed(cardElement(), "image-leftovers")[0];
  assert.equal(text(leftovers.find("h3")), "Leftover VMs");
  assert.deepEqual(classed(leftovers, "image-line").map(text), [
    "app-1-20261104033907412: the next start removes it.",
    "old-1-20261103020000000: from a pool no longer configured; macOS Runner Host says how to delete it.",
  ]);
  assert.equal(
    text(classed(cardElement(), "image-note")[0]),
    "A golden VM's name comes from Marshal's version.",
  );
});

test("the card shows no warning, no button and no link, and a card with nothing to list draws no leftovers", async () => {
  const inside = [...cardElement().descendants()];
  assert.deepEqual(
    inside.filter(
      (element) =>
        element.tag === "button" || element.getAttribute("role") === "link",
    ),
    [],
  );
  assert.equal(inside.filter((element) => element.tag === "a").length, 0);
  await show(viewOf({}));
  assert.equal(classed(cardElement(), "image-block").length, 1);
  assert.equal(classed(cardElement(), "image-note").length, 0);
});

test("the footer holds the request budget, the configuration line and the note, and no image line", async () => {
  await show(viewOf({}));
  const footer = elements().find((element) => element.tag === "footer");
  assert.deepEqual(footer.children.filter((child) => child.tag).map(text), [
    "GitHub requests: 4,210 of 5,000 left this hour",
    "config.toml",
    "",
  ]);
});

test("Show the image selects Pools, moves focus to the heading and asks the app for nothing", async () => {
  await show(viewOf({}));
  selectTab("tokens");
  assert.equal(selectedTab(), "tokens");
  calls.length = 0;
  links()[0].dispatchEvent({
    type: "keydown",
    key: "Enter",
    preventDefault() {},
  });
  await settle();
  assert.equal(selectedTab(), "pools");
  assert.equal(document.activeElement, withKey(KEY));
  assert.deepEqual(calls, []);
});

test("focus holds on the heading across a redraw, whatever the view changes", async () => {
  await show(viewOf({ images: [READY, BASE], subjects: ["golden VM"] }));
  assert.equal(focusedKey(), KEY);
  await show(
    viewOf({
      images: [BASE],
      leftovers: {
        heading: "Leftover VMs",
        lines: ["a: the next start removes it."],
      },
    }),
  );
  assert.equal(focusedKey(), KEY);
  assert.equal(document.activeElement, withKey(KEY));
});

test("a redraw while the heading has no focus does not take focus to it", async () => {
  withKey("tab:pools").focus();
  await show(viewOf({ images: [BASE] }));
  assert.equal(focusedKey(), "tab:pools");
});

test("two images' links keep a key each, and focus stays on the one it was on", async () => {
  await show(viewOf({ subjects: ["golden VM", "golden macOS VM"] }));
  const keys = links().map((link) => link.getAttribute("data-key"));
  assert.deepEqual(keys, [
    "banner-link:image_out_of_date:golden VM:jump:image-card",
    "banner-link:image_out_of_date:golden macOS VM:jump:image-card",
  ]);
  links()[1].focus();
  await show(
    viewOf({ subjects: ["golden VM", "golden macOS VM"], images: [BASE] }),
  );
  assert.equal(focusedKey(), keys[1]);
  await show(viewOf({ subjects: ["golden macOS VM"] }));
  assert.equal(focusedKey(), keys[1]);
});

test("a target the view does not draw leaves focus where it was", async () => {
  await show(viewOf({ key: "another-card" }));
  assert.equal(withKey(KEY), undefined);
  selectTab("tokens");
  links()[0].focus();
  const before = document.activeElement;
  links()[0].dispatchEvent({ type: "click" });
  await settle();
  assert.equal(document.activeElement, before);
  assert.equal(focusedKey(), links()[0].getAttribute("data-key"));
});

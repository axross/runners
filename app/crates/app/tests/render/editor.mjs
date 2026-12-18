// the bundled page, real CSS and Chromium accessibility tree over Rust-generated
// views and shaped command fixtures. Native IPC and assistive technology stay separate.

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import path from "node:path";
import { chromium } from "playwright-core";
import { bridge } from "./bridge.mjs";
import {
  accessibility,
  bandHeights,
  budgetLineKeepsItsInterval,
  contextLineKeepsItsCounts,
  footerButtonsPlace,
  datesStayWhole,
  geometryAndContrast,
  imageCardIsDrawn,
  labelsLeadIsLow,
  labelsLineLines,
  labelsStayWhole,
  logFolderDialog,
  messageLink,
  regionLook,
  settingsAccessibility,
} from "./checks.mjs";
import { worstCaseRegion } from "./worst-case.mjs";

const root = fileURLToPath(new URL("../../../../../", import.meta.url));
const frontend = path.join(root, "app/crates/app/frontend");
const output = path.join(root, "app/target/render/output");
const pin = JSON.parse(
  await readFile(new URL("browser.json", import.meta.url)),
);
const policy = JSON.parse(
  await readFile(path.join(root, "app/crates/app/tauri.conf.json")),
).app.security.csp;
const key = (page, name) => page.locator(`[data-key=${JSON.stringify(name)}]`);
const active = (page) =>
  page.evaluate(() => document.activeElement?.dataset.key);
// the sentence the app's command rejects with when the folder does not open
const logFolderRefusal = (profile, folder) =>
  `The log folder ${folder} did not open: ${profile === "axpc" ? "Access is denied. (os error 5)" : "Permission denied (os error 13)"}`;
const openLogFolderCalls = (page) =>
  page.evaluate(() =>
    window.__fixture.calls.filter((call) => call.command === "open_log_folder"),
  );
// the dialog's title, which every failure of Open Log Folder is told under
const logFolderTitle = "Marshal could not open the log folder";
// fails the command with `sentence`, presses Enter and waits for the dialog that says it
async function pressWhileFailing(page, sentence) {
  await page.evaluate((text) => {
    window.__fixture.openLogFolderError = text;
  }, sentence);
  await page.keyboard.press("Enter");
  await page.locator("#layer .dialog").waitFor();
  assert.equal(
    await page.locator("#layer .dialog-text p").innerText(),
    sentence,
  );
}
// the sentence the app's command rejects with when the folder is not there
const logFolderMissing = (folder) => `The log folder ${folder} does not exist.`;
// each way the dialog's check has to catch: a role, a description, an inert page and a second
// button taken away or added, which the open dialog is given in turn and then as it was
async function dialogMutationsFail(page, body) {
  const dialog = page.locator("#layer .dialog");
  const describedby = await dialog.getAttribute("aria-describedby");
  for (const [expected, mutate, restore] of [
    [
      /no alert dialog/,
      (el) => el.removeAttribute("role"),
      (el) => el.setAttribute("role", "alertdialog"),
    ],
    [
      /accessible description/,
      (el) => el.removeAttribute("aria-describedby"),
      (el, id) => el.setAttribute("aria-describedby", id),
    ],
    [
      /not inert/,
      () => {
        document.getElementById("app").inert = false;
      },
      () => {
        document.getElementById("app").inert = true;
      },
    ],
    [
      /not inert, or the dialog has another control/,
      (el) => {
        const extra = document.createElement("button");
        extra.textContent = "Cancel";
        extra.id = "extra";
        el.append(extra);
      },
      () => document.getElementById("extra").remove(),
    ],
  ]) {
    await dialog.evaluate(mutate, describedby);
    await assert.rejects(
      logFolderDialog(page, { title: logFolderTitle, body }),
      expected,
    );
    await dialog.evaluate(restore, describedby);
  }
  // restored, it passes again
  await logFolderDialog(page, { title: logFolderTitle, body });
}
// closes the dialog with Enter on its button; focus is on the pressed `opener` again
async function closeLogFolderDialog(page, opener) {
  await page.keyboard.press("Enter");
  assert.equal(await page.locator("#layer .dialog").count(), 0);
  assert.equal(await page.locator("#app").evaluate((el) => el.inert), false);
  assert.equal(
    await active(page),
    opener,
    "focus did not return to the Open Log Folder link or button",
  );
}
// the region of messages that leads the list, found by its role and name: the page draws
// one only while the view has a message to put in it
const messagesRegions = (page) =>
  page.getByRole("region", { name: "Messages", exact: true });
// the one region leads the list and holds its heading row, then the state message as its own
// banner, then the items, each a banner in a list item of the region's list, in the order the
// view gives them
async function messagesAreInRegion(page, { state, items }, label) {
  const region = messagesRegions(page);
  assert.equal(await region.count(), 1, `${label}: the regions`);
  assert.ok(
    await region.evaluate(
      (element) =>
        element === document.querySelector(".scroller").firstElementChild,
    ),
    `${label}: the region leads the list`,
  );
  assert.deepEqual(
    await region.evaluate((element) =>
      [...element.children].map((child) =>
        child.matches(".region-head")
          ? "head"
          : child.matches("ul")
            ? "list"
            : child.dataset.kind,
      ),
    ),
    ["head", ...(state ? [state] : []), ...(items.length ? ["list"] : [])],
    `${label}: the region's order`,
  );
  assert.equal(
    await region.locator(":scope > .banner").count(),
    state ? 1 : 0,
    `${label}: the state messages`,
  );
  if (state)
    assert.equal(
      await region.locator(":scope > .banner").getAttribute("data-kind"),
      state,
      `${label}: the state message`,
    );
  assert.deepEqual(
    await region
      .locator(":scope > ul > li > .banner")
      .evaluateAll((boxes) => boxes.map((box) => box.dataset.kind)),
    items,
    `${label}: the items`,
  );
  assert.equal(
    await region.locator(":scope > ul > li").count(),
    items.length,
    `${label}: the list items`,
  );
}
// whether the list begins at its tabs' panels, with nothing drawn before them
const listStartsAtItsPanels = (page) =>
  page.evaluate(() =>
    document
      .querySelector(".scroller")
      .firstElementChild.classList.contains("panel"),
  );
// an item with a jump: its heading and lines as the view gives them, then its link, pressed
// from the keyboard, which selects the tab and moves focus to the target the view's jump
// names; the page follows the jump and decides nothing. Show Updates leads to the Updates row,
// a `tabindex=-1` block, which then holds a focus ring that is drawn inside its own box; Show
// the token leads to a token's action, a pill, which holds the ring every button does, at a 2 px
// offset; Show the image leads to the image card's heading, a `tabindex=-1` heading, which holds
// the same ring. The state after the jump is measured with the ring, at the top of the list as the
// other focused states are
async function itemAndJump(page, failures, item, label) {
  // the item with a link of its kind, among the others the region holds, which may have links
  // of their own
  const box = messagesRegions(page)
    .locator(`.banner[data-kind="${item.kind}"]`)
    .filter({ has: page.locator("[role=link]") });
  assert.equal(
    await box.locator(".label").textContent(),
    `${item.tone_word}${item.heading}`,
    `${label}: the item's heading`,
  );
  assert.deepEqual(
    await box.locator(".banner-body > p:not(.label)").allInnerTexts(),
    item.lines,
    `${label}: the item's lines`,
  );
  const link = box.locator(".banner-actions [role=link]");
  assert.equal(await link.count(), 1, `${label}: the item's links`);
  assert.equal(await link.innerText(), item.link.label, `${label}: the link`);
  // a keyboard user reaches the link and presses Enter on it
  const { tab, target } = item.link.opens.jump;
  const offset = tab === "settings" ? "-3px" : "2px";
  await page.mouse.move(0, 0);
  await page.keyboard.press("Tab");
  await link.focus();
  await page.keyboard.press("Enter");
  assert.equal(
    await key(page, `tab:${tab}`).getAttribute("aria-selected"),
    "true",
    `${label}: the ${tab} tab is selected after the jump`,
  );
  assert.deepEqual(
    await page
      .locator("[role=tabpanel]:not([hidden])")
      .evaluateAll((panels) => panels.map((panel) => panel.id)),
    [`panel-${tab}`],
    `${label}: the visible panel after the jump`,
  );
  assert.equal(await active(page), target, `${label}: focus after the jump`);
  // the target is drawn with the ring a keyboard-focused element has, and the jump brought the
  // whole of the element into the list's view; a pill's ring sits 2 px outside it, which this
  // check does not measure
  const row = key(page, target);
  assert.deepEqual(
    await row.evaluate((element) => {
      const style = getComputedStyle(element);
      const list = element.closest(".scroller").getBoundingClientRect();
      const rect = element.getBoundingClientRect();
      return {
        visible: element.matches(":focus-visible"),
        ring: [style.outlineStyle, style.outlineWidth, style.outlineOffset],
        inside:
          rect.left >= list.left - 0.5 &&
          rect.right <= list.right + 0.5 &&
          rect.top >= list.top - 0.5 &&
          rect.bottom <= list.bottom + 0.5,
      };
    }),
    { visible: true, ring: ["solid", "3px", offset], inside: true },
    `${label}: the target's focus ring after the jump`,
  );
  // measured at the top of the list, as the other focused states are, with focus still on the row
  await key(page, "scroller").evaluate((element) => {
    element.scrollTop = 0;
  });
  assert.equal(await active(page), target, `${label}: focus kept`);
  const measured = await geometryAndContrast(page);
  assert.notEqual(
    measured.focusContrast,
    null,
    `${label}: no focus was measured on the target`,
  );
  await record(page, failures, `${label}-jump`, measured);
}
// the two Reload config.toml buttons: the footer's is drawn with the editor, and the
// configuration's item has one only while its step is Reload config.toml. Both read "Reload
// config.toml", and each accessible name says where its button is. The names are read from
// Chromium's accessibility tree, as the Open Log Folder link's is
const reloadFromItem = "Reload config.toml in the configuration warning";
const reloadFromFooter = "Reload config.toml on the configuration line";
async function reloadButtonNames(page) {
  const session = await page.context().newCDPSession(page);
  try {
    await session.send("DOM.getDocument");
    const { nodes } = await session.send("Accessibility.getFullAXTree");
    return nodes
      .filter(
        (node) =>
          !node.ignored &&
          node.role?.value === "button" &&
          node.name?.value.startsWith("Reload config.toml"),
      )
      .map((node) => node.name.value);
  } finally {
    await session.detach();
  }
}
async function reloadButtons(page, { item }, label) {
  assert.deepEqual(
    (await reloadButtonNames(page)).sort(),
    (item ? [reloadFromFooter, reloadFromItem] : [reloadFromFooter]).sort(),
    `${label}: the names of the Reload config.toml buttons in the tree`,
  );
  for (const name of item
    ? ["reload-config", "banner:reload_configuration"]
    : ["reload-config"])
    assert.equal(
      await key(page, name).innerText(),
      "Reload config.toml",
      `${label}: the visible label of ${name}`,
    );
  // an item's action is never solid
  if (item)
    assert.deepEqual(
      await key(page, "banner:reload_configuration").evaluate((element) => [
        element.classList.contains("tonal"),
        element.classList.contains("solid"),
      ]),
      [true, false],
      `${label}: the item's button look is not tonal`,
    );
  assert.equal(
    await messagesRegions(page)
      .locator('[data-key="banner:reload_configuration"]')
      .count(),
    item ? 1 : 0,
    `${label}: the item's Reload config.toml button is in the region`,
  );
}
// each button's name, spoilt, must fail the check: a button named by its label alone, or by
// the other's name, is not found as it is meant to be
async function reloadNamesAreChecked(page, { item }, label) {
  const spoilt = async (name, spoilName) => {
    const button = key(page, name);
    const kept = await button.getAttribute("aria-label");
    await button.evaluate((element, value) => {
      element.setAttribute("aria-label", value);
    }, spoilName);
    await assert.rejects(
      reloadButtons(page, { item }, label),
      /names of the Reload config\.toml buttons/,
    );
    await button.evaluate((element, value) => {
      element.setAttribute("aria-label", value);
    }, kept);
  };
  await spoilt("reload-config", "Reload config.toml");
  if (item) await spoilt("banner:reload_configuration", reloadFromFooter);
  // an item's button that is solid, or not tonal, must fail too
  if (item) {
    const button = key(page, "banner:reload_configuration");
    await button.evaluate((element) =>
      element.classList.replace("tonal", "solid"),
    );
    await assert.rejects(
      reloadButtons(page, { item }, label),
      /the item's button look is not tonal/,
    );
    await button.evaluate((element) =>
      element.classList.replace("solid", "tonal"),
    );
  }
  // restored, it passes again
  await reloadButtons(page, { item }, label);
}
// the states whose message names the log folder, each with the link the page draws on it,
// where it says so, and whether its window has a header, which decides the pool names the
// accessibility check expects. `banners` is how many messages the list's region holds when it
// is not the one: the restart limit's fixture also has the image item of its runner that may
// be newer
const logFolderStates = {
  "no-agent": {
    link: "link:log_folder",
    saysIn: ".full-text",
    says: (folder) => `The log in ${folder} says why.`,
    header: false,
  },
  "build-failed": {
    banner: "build_failed",
    link: "banner-link:build_failed:log_folder",
    saysIn: ".region > .banner",
    says: (folder) => `output is in the log in ${folder}.`,
    header: true,
    line: {
      axpc: "Stopped since today 03:45 · the image build failed",
      axmc: "Stopped since today 03:45 · the golden VM build failed",
    },
  },
  "restart-limit": {
    banner: "restart_limit",
    link: "banner-link:restart_limit:log_folder",
    saysIn: ".region > .banner",
    banners: 2,
    says: (folder) => `The log in ${folder} says why.`,
    header: true,
    line: {
      axpc: "Stopped since today 03:41 · the runtime core failed 4\u00a0times",
      axmc: "Stopped since today 03:41 · the runtime core failed 4\u00a0times",
    },
    // the counts its line holds
    counts: 1,
  },
};
// the Linux golden VM's verdict for an image that does not match, as the agent words it
const tartMismatch =
  "mismatch (golden VM version 1 and image contract 2, CLI golden VM version 2 and image contract 3)";
// the context line of the recorded running state, on each host
const runningLine =
  "Running since today 03:15 \u00b7 3\u00a0pools, 1\u00a0skipped";
// the states that are drawn for their header's context line, each the recorded fixture of
// a state whose context line differs from the calm one, with the options and the line it
// says on each host
const contextLineStates = {
  "waiting-for-docker": {
    fixture: "waiting_for_docker",
    line: {
      axpc: "Waiting for Docker · running since today 03:15 · 3\u00a0pools",
      axmc: "Waiting for Tart · running since today 03:15 · 3\u00a0pools",
    },
    // a warning state message, which takes the neutral band
    messages: {
      state: "waiting_for_docker",
      items: ["image_may_be_out_of_date"],
    },
  },
  // the first launch: the state message of the image that cannot run jobs, and one item, no
  // token, in the region's list, so that the items' structure and spacing are measured
  "first-launch": {
    fixture: "first_launch",
    // the window opens on the Tokens tab, so the Pools tab's key the page is otherwise ready
    // on is hidden, and the page is ready once its own line shows
    ready: "line",
    line: {
      axpc: "Stopped since today 03:41 · the runner image cannot run jobs",
      axmc: "Stopped since today 03:41 · the golden VM cannot run jobs",
    },
    messages: { state: "image_cannot_run_jobs", items: ["no_tokens"] },
  },
  // a network stop with a resume armed: its line takes two lines at 880 px, and the header
  // grows from 104 to 122 px with it
  "stop-armed": {
    fixture: "newer_agent_stopped",
    options: (mac) => [
      "--stop-reason",
      `network_changed=${mac ? "the primary network changed (en0 to en1), so every runner was stopped" : "the primary network changed (Wi-Fi 12 to Ethernet 3), so every runner was stopped"}`,
      "--resume",
      "waiting",
    ],
    line: {
      axpc: "Stopped after a network change since today 03:40 · the runners start again on the network they stopped on",
      axmc: "Stopped after a network change since today 03:40 · the runners start again on the network they stopped on",
    },
    messages: {
      state: "stopped_for_another_reason",
      items: ["image_may_be_out_of_date"],
    },
    twoLinesAt880: true,
  },
  // resuming too often: the cause is in the line's clause, and no resume is armed
  "stop-too-often": {
    fixture: "newer_agent_stopped",
    options: (mac) => [
      "--stop-reason",
      `resumed_too_often=${mac ? "the Mac slept, so every runner was stopped" : "Windows slept, so every runner was stopped"}; the runners resumed 5 times within an hour, so they will not start again on their own`,
    ],
    line: {
      axpc: "Stopped since today 03:40 · the runners resumed too often",
      axmc: "Stopped since today 03:40 · the runners resumed too often",
    },
    messages: {
      state: "stopped_for_another_reason",
      items: ["image_may_be_out_of_date"],
    },
  },
  // a network stop on a network with no gateway hardware address, drawn on the Mac
  "stop-no-gateway": {
    fixture: "newer_agent_stopped",
    profiles: ["axmc"],
    options: () => [
      "--stop-reason",
      "network_changed=the primary network changed (en0 to en1), so every runner was stopped",
      "--resume",
      "no_gateway",
    ],
    line: { axmc: "Stopped after a network change since today 03:40" },
    messages: {
      state: "stopped_for_another_reason",
      items: ["image_may_be_out_of_date"],
    },
  },
  // the configuration's items on a running host whose agent offers the editor: the last
  // valid configuration kept while config.toml has a problem, whose item carries Reload
  // config.toml; the same with a migration of config.json waiting, whose two items carry
  // no button; and config.json run after a migration that could not write config.toml
  "configuration-last-valid": {
    fixture: "running",
    options: () => ["--agent-offers-editor", "--configuration", "last-valid"],
    line: { axpc: runningLine, axmc: runningLine },
    messages: {
      state: null,
      items: ["image_may_be_out_of_date", "configuration_last_valid"],
    },
    reload: { item: true },
  },
  "configuration-pending": {
    fixture: "running",
    options: () => [
      "--agent-offers-editor",
      "--configuration",
      "last-valid-pending",
    ],
    line: { axpc: runningLine, axmc: runningLine },
    messages: {
      state: null,
      items: [
        "image_may_be_out_of_date",
        "configuration_last_valid",
        "configuration_pending",
      ],
    },
    reload: { item: false },
  },
  "configuration-json": {
    fixture: "running",
    options: () => ["--agent-offers-editor", "--configuration", "json"],
    line: { axpc: runningLine, axmc: runningLine },
    messages: {
      state: null,
      items: ["image_may_be_out_of_date", "configuration_json"],
    },
    reload: { item: false },
  },
  // the notes about GitHub status on a running host: the agent does not report it, the agent
  // has no room for another subscription and the window asks again, and an oversize report
  // that left three runners out beside the budget line; each is one note, neutral, with no
  // button, and the footer holds only the budget line: none for the first two, the one for
  // the third (`githubLines`, checked in the view and on the page)
  "github-unavailable": {
    fixture: "running",
    options: () => ["--agent-offers-editor", "--github-feed", "unavailable"],
    line: { axpc: runningLine, axmc: runningLine },
    messages: {
      state: null,
      items: ["image_may_be_out_of_date", "github_unavailable"],
    },
    githubLines: 0,
  },
  "github-for-now": {
    fixture: "running",
    options: () => ["--agent-offers-editor", "--github-feed", "for-now"],
    line: { axpc: runningLine, axmc: runningLine },
    messages: {
      state: null,
      items: ["image_may_be_out_of_date", "github_unavailable_for_now"],
    },
    githubLines: 0,
  },
  "github-oversize": {
    fixture: "running",
    options: () => [
      "--agent-offers-editor",
      "--github",
      "crates/view/tests/fixtures/github/running.json",
      "--github-omitted",
      "3",
    ],
    line: {
      axpc: `${runningLine} \u00b7 2\u00a0running jobs`,
      axmc: `${runningLine} \u00b7 2\u00a0running jobs`,
    },
    messages: {
      state: null,
      items: ["image_may_be_out_of_date", "github_oversize"],
    },
    githubLines: 1,
  },
  // an update that did not install, each a warning of the region with the link Show Updates
  // that jumps to the Updates row (`jump`, checked on the page): a signature that did not
  // verify on Windows, and on the Mac the copy that cannot replace itself, with its long path
  // in the reason, and the copy that installed the update but did not open it
  "update-failed": {
    fixture: "running",
    profiles: ["axpc"],
    options: () => ["--agent-offers-editor", "--update", "failed-signature"],
    line: { axpc: runningLine },
    messages: {
      state: null,
      items: ["image_may_be_out_of_date", "update_failed"],
    },
    jump: "update_failed",
  },
  "update-cannot-replace": {
    fixture: "running",
    profiles: ["axmc"],
    options: () => [
      "--agent-offers-editor",
      "--update",
      "failed-cannot-replace",
    ],
    line: { axmc: runningLine },
    messages: {
      state: null,
      items: ["image_may_be_out_of_date", "update_failed"],
    },
    jump: "update_failed",
  },
  "update-not-opened": {
    fixture: "running",
    profiles: ["axmc"],
    options: () => ["--agent-offers-editor", "--update", "failed-not-opened"],
    line: { axmc: runningLine },
    messages: {
      state: null,
      items: ["image_may_be_out_of_date", "update_failed"],
    },
    jump: "update_failed",
  },
  // the listeners that are not listening for a cause, on the Windows fixture of six on-demand
  // pools: another listener, a rejected scale set and a failed token store, each a warning of
  // the region, the last with the link Show the token that jumps to the token's action on the
  // Tokens tab (`jump`, checked on the page). The line is the calm state's, the same fixture
  "listener-items": {
    fixture: "on_demand",
    profiles: ["axpc"],
    options: () => [
      "--github",
      "crates/view/tests/fixtures/github/running.json",
    ],
    line: {
      axpc: "Running since today 03:15 \u00b7 7\u00a0pools \u00b7 5\u00a0on-demand pools not listening \u00b7 1\u00a0running job",
    },
    messages: {
      state: null,
      items: ["not_listening", "not_listening", "not_listening"],
    },
    jump: "not_listening",
  },
  // the items about the images, each a state of the region drawn on both hosts, each with the
  // link Show the image that jumps to the image card's heading (`jump`, checked on the page):
  // an image that may be out of date, for a runner that may be newer
  // (the recorded running state's); an image out of date for its packages, whose runner is a
  // long sentence of its own, with the step for running runners; one out of date after Stop
  // All, with the step for stopped runners beside the state message; an image that does not
  // match, whose stop gives it a state message too; one that does not match while every runner
  // backs off, where the state message keeps only its rows' line; and a build that was
  // stopped, on the Mac naming the golden macOS VM it was on. The Mac draws the Linux golden
  // VM's longer mismatch line
  "image-may-be-out-of-date": {
    fixture: "running",
    line: { axpc: runningLine, axmc: runningLine },
    messages: { state: null, items: ["image_may_be_out_of_date"] },
    jump: "image_may_be_out_of_date",
  },
  "image-out-of-date": {
    fixture: "packages_old",
    line: { axpc: runningLine, axmc: runningLine },
    messages: { state: null, items: ["image_out_of_date"] },
    jump: "image_out_of_date",
  },
  "image-out-of-date-stopped": {
    fixture: "image_out_of_date_stopped",
    line: {
      axpc: "Stopped by you since today 03:40",
      axmc: "Stopped by you since today 03:40",
    },
    messages: { state: "stopped_by_you", items: ["image_out_of_date"] },
    jump: "image_out_of_date",
  },
  "image-mismatch": {
    fixture: "stopped_image_mismatch",
    options: (mac) => (mac ? ["--image-verdict", tartMismatch] : []),
    line: {
      axpc: "Stopped since today 03:41 \u00b7 the runner image cannot run jobs",
      axmc: "Stopped since today 03:41 \u00b7 the golden VM cannot run jobs",
    },
    messages: {
      state: "image_cannot_run_jobs",
      items: ["image_does_not_match"],
    },
    jump: "image_does_not_match",
  },
  "image-mismatch-backing-off": {
    fixture: "every_runner_backing_off_image",
    options: (mac) => (mac ? ["--image-verdict", tartMismatch] : []),
    line: {
      axpc: "Running since today 03:15 \u00b7 1\u00a0pool",
      axmc: "Running since today 03:15 \u00b7 1\u00a0pool",
    },
    messages: {
      state: "every_runner_backs_off",
      items: ["image_does_not_match"],
    },
  },
  "build-stopped": {
    fixture: "build_cancelled",
    options: (mac) =>
      mac
        ? [
            "--golden-macos-vm",
            "--golden-vms",
            "actions-runner:local=ready,golden macOS VM=cancelled",
          ]
        : [],
    line: {
      axpc: "Stopped by you since today 03:45",
      axmc: "Stopped by you since today 03:45",
    },
    messages: { state: "stopped_by_you", items: ["build_stopped"] },
    jump: "build_stopped",
  },
  // the image card in the states of its blocks that the scenarios above do not draw, each
  // beside the state message it has: a build that runs, an image that is not built, no usable
  // configuration (the card's note, the Mac's two golden VMs not checked), the containers or
  // VMs a stop left, and on the Mac a VM of a pool no longer configured, whose line is the
  // longest, and the golden macOS VM or the Linux golden VM that no pool uses. A page that is not a list has no card
  "image-card-building": {
    fixture: "building",
    options: (mac) => (mac ? ["--golden-macos-vm"] : []),
    ready: "line",
    line: {
      axpc: "Building the runner image since today 03:43",
      axmc: "Building the golden VM since today 03:43",
    },
    messages: { state: "building", items: [] },
  },
  "image-card-missing": {
    fixture: "stopped_image_missing",
    options: (mac) => (mac ? ["--golden-macos-vm"] : []),
    ready: "line",
    line: {
      axpc: "Stopped since today 03:41 \u00b7 the runner image cannot run jobs",
      axmc: "Stopped since today 03:41 \u00b7 the golden VM cannot run jobs",
    },
    messages: { state: "image_cannot_run_jobs", items: [] },
  },
  "image-card-no-configuration": {
    fixture: "stopped_no_configuration",
    ready: "line",
    line: {
      axpc: "Stopped since today 03:41 \u00b7 there is no configuration",
      axmc: "Stopped since today 03:41 \u00b7 there is no configuration",
    },
    messages: { state: "no_configuration", items: [] },
  },
  "image-card-leftovers": {
    fixture: "leftover",
    options: (mac) => (mac ? ["--golden-macos-vm"] : []),
    ready: "line",
    line: {
      axpc: "Stopped by you since today 03:40",
      axmc: "Stopped by you since today 03:40",
    },
    messages: { state: "stopped_by_you", items: ["image_may_be_out_of_date"] },
  },
  // the Mac's golden macOS VM when no pool runs on macOS: Not used, with its Use row
  "image-card-not-used": {
    fixture: "leftover",
    profiles: ["axmc"],
    options: () => ["--golden-macos-vm-not-used"],
    ready: "line",
    line: { axmc: "Stopped by you since today 03:40" },
    messages: { state: "stopped_by_you", items: ["image_may_be_out_of_date"] },
  },
  // and the Mac's Linux golden VM when no pool runs on Linux, beside a golden macOS VM that is used
  "image-card-not-used-linux": {
    fixture: "leftover",
    profiles: ["axmc"],
    options: () => [
      "--golden-macos-vm",
      "--image-verdict",
      "not used, no Linux pool",
    ],
    ready: "line",
    line: { axmc: "Stopped by you since today 03:40" },
    messages: { state: "stopped_by_you", items: [] },
  },
  "image-card-leftover-unconfigured": {
    fixture: "leftover",
    profiles: ["axmc"],
    options: () => [
      "--golden-macos-vm",
      "--leftover",
      "vm_unconfigured_pool=old-1-20261103020000000",
    ],
    ready: "line",
    line: { axmc: "Stopped by you since today 03:40" },
    messages: { state: "stopped_by_you", items: ["image_may_be_out_of_date"] },
  },
  // the runtime core restarting: the time of the restart, then the line a running state has
  restarting: {
    fixture: "restarting",
    // the editor is unavailable and no pool is listed, and the static page already has a
    // heading and a description, so the page is ready once its own line shows
    ready: "line",
    line: {
      axpc: "Restarting after a failure at 03:52 · running since today 03:15",
      axmc: "Restarting after a failure at 03:52 · running since today 03:15",
    },
    messages: {
      state: "restarting",
      items: ["image_may_be_out_of_date"],
    },
  },
  // the longest running line, on a host whose always-on runners are all up: a skipped
  // on-demand pool does not listen, two on-demand runners run and GitHub reports jobs. the
  // line takes two lines at 880 px, the view's icon is some not up, and each of its four
  // counts holds to its word.
  "listener-not-listening": {
    fixture: "listener_not_listening",
    options: () => [
      "--github",
      "crates/view/tests/fixtures/github/running.json",
    ],
    icon: "some_not_up",
    line: {
      axpc: "Running since today 03:15 · 4\u00a0pools, 1\u00a0skipped · ci-large not listening · 2\u00a0on-demand runners running · 2\u00a0running jobs",
      axmc: "Running since today 03:15 · 4\u00a0pools, 1\u00a0skipped · ci-large not listening · 2\u00a0on-demand runners running · 2\u00a0running jobs",
    },
    twoLinesAt880: true,
    counts: 4,
  },
  // a host with only on-demand pools whose listeners all listen: its heading says so, the
  // glyph is all up, and the line counts its pools and the one on-demand runner running
  "on-demand-only": {
    fixture: "on_demand_only",
    heading: "All on-demand pools listening",
    icon: "all_up",
    line: {
      axpc: "Running since today 03:15 · 2\u00a0pools · 1\u00a0on-demand runner running",
      axmc: "Running since today 03:15 · 2\u00a0pools · 1\u00a0on-demand runner running",
    },
    counts: 2,
  },
  // the same host after Stop All: the longest of the headings that count listeners
  "on-demand-only-stopping": {
    fixture: "on_demand_only",
    options: () => ["--pending", "stop-all"],
    // the page's own readiness is the line, as for the restarting state
    ready: "line",
    heading: "2 of 2 on-demand pools listening",
    icon: "some_not_up",
    line: {
      axpc: "Stopping since today 03:52",
      axmc: "Stopping since today 03:52",
    },
  },
  // a sleep stop with no resume armed: the stopped-by-an-error glyph, and the cause alone
  "stop-unarmed": {
    fixture: "newer_agent_stopped",
    options: (mac) => [
      "--stop-reason",
      `slept=${mac ? "the Mac slept, so every runner was stopped" : "Windows slept, so every runner was stopped"}`,
    ],
    line: {
      axpc: "Stopped after a sleep since today 03:40",
      axmc: "Stopped after a sleep since today 03:40",
    },
  },
};
// the labels line of the always-on cards, each state the recorded fixture of a list with
// the labels the snapshot predates added by `--labels`. `cards` says, per host and pool,
// the labels the agent reports (an array), that it does not report them ("not reported"), or that
// the card has no line (null, which is also what a pool left out has)
const notReported = "not reported";
const hostLabels = {
  axpc: ["self-hosted", "linux", "x64", "axpc"],
  // a native macOS pool's and a Linux pool's, as cli/src/profile.rs registers them
  macos: ["self-hosted", "macOS", "ARM64", "axmc"],
  linux: ["self-hosted", "linux", "ARM64", "axmc"],
};
const longLabels = [
  "self-hosted",
  "linux",
  "x64",
  "gpu",
  "cuda-12",
  "docker-layer-cache",
  "large-disk",
  "owner-app-integration",
  "nightly",
  "arm-cross-compile",
  "windows-sdk-mirror",
  "release-signing",
];
// a label with no hyphen, wider than the line at either width: it breaks inside, which
// is the one break a label may take
const overWideLabel = "overwide".repeat(20);
// a pair of labels that each fit the 480 px line and do not fit it together, the second
// made of short hyphen-separated segments: where labels may break at a hyphen the second
// breaks there, and where each is kept whole it moves to the next line
const pairedLabels = [
  "monument".repeat(4) + "mo",
  "ab-cd-ef-gh-no-pq-rs-uv-wx-yz-ao-bp-cq-dr-ex-fy",
];
const labelsSentence =
  "Labels unavailable: the running agent does not report them.";
const labelStates = {
  // a running card, a skipped one and, on the second, the longest list and, on the third,
  // a label wider than the line; the Mac draws a Linux pool and two native macOS pools
  "labels-running": {
    fixture: () => "running",
    cards: {
      axpc: {
        app: hostLabels.axpc,
        site: longLabels,
        docs: [...hostLabels.axpc.slice(0, 3), overWideLabel, "axpc"],
      },
      axmc: {
        app: hostLabels.linux,
        site: hostLabels.macos,
        docs: hostLabels.macos,
      },
    },
  },
  // pools stopped by you, one of them with the pair of labels, and a skipped one that
  // reports an empty list: the labels they register with when they run
  "labels-stopped": {
    fixture: () => "stopped_by_you",
    cards: {
      axpc: { app: hostLabels.axpc, site: pairedLabels, docs: [] },
      axmc: { app: hostLabels.linux, site: hostLabels.macos, docs: [] },
    },
  },
  "labels-backing-off": {
    fixture: () => "every_runner_backing_off",
    cards: { axpc: { app: hostLabels.axpc }, axmc: { app: hostLabels.linux } },
  },
  // an agent that does not report them, beside the on-demand cards, which have no line
  "labels-not-reported": {
    fixture: (mac) => (mac ? "on_demand_mac" : "on_demand"),
    cards: { axpc: { site: notReported }, axmc: { native: notReported } },
  },
};
/** the options that give each pool of a labels state its labels. */
const labelOptions = (state, profile) =>
  Object.entries(labelStates[state].cards[profile])
    .filter(([, labels]) => Array.isArray(labels))
    .flatMap(([pool, labels]) => ["--labels", `${pool}=${labels.join(",")}`]);
/** the line a card with these labels says: null where it says none. */
const labelsLineOf = (labels) =>
  Array.isArray(labels)
    ? `Labels: ${labels.length > 0 ? labels.join(", ") : "none"}`
    : labels === notReported
      ? labelsSentence
      : null;
const scenarios = [
  "default",
  "edit",
  "removing",
  "host",
  "checking",
  "review",
  "review-tokens",
  "applied",
  "refused",
  "changed",
  "unwritable",
  "lost",
  "invalid",
  "omitted",
  "unusable",
  "missing",
  "too-large",
  "busy",
  "stopped",
];
const editingReason =
  "Settings cannot be changed while the configuration is open for editing. Apply, discard or close your changes first.";
// the header and the footer together, at the default size, on each host. The footer has no
// image line: the image card says what the image check found, and the Mac's bound is higher
// because its host settings line lists more settings and wraps to two lines at that width
const bandBounds = { axpc: 192, axmc: 208 };
// the calm state's context line, read from the view's dump with the state's options. The
// Windows fixture has six on-demand pools and none runs, and five of their listeners do
// not listen, which its line counts; the Mac's has one on-demand runner running. Each count
// is joined to its word by a no-break space.
const calmLine = {
  axpc: "Running since today 03:15 · 7\u00a0pools · 5\u00a0on-demand pools not listening · 1\u00a0running job",
  axmc: "Running since today 03:15 · 3\u00a0pools · 1\u00a0on-demand runner running",
};
// the counts that line holds
const calmCounts = { axpc: 3, axmc: 2 };
// the items the region holds: three of the Windows fixture's listeners do not listen for a
// cause (another listener holds the scale set, GitHub rejected it, the token store failed)
const calmItems = { axpc: 3, axmc: 0 };
// what the Mac's web view reports, so that the page marks itself as it does there
const macUserAgent =
  "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15";
// the confirmation window's own size, which the app fixes: read from WIDTH and HEIGHT in
// app/crates/app/src/confirmation.rs, so that the fit check follows a change there
const confirmationSource = await readFile(
  path.join(root, "app/crates/app/src/confirmation.rs"),
  "utf8",
);
const confirmationConstant = (name) => {
  const found = confirmationSource.match(
    new RegExp(`^const ${name}: f64 = (\\d+(?:\\.\\d+)?);`, "m"),
  );
  assert.ok(found, `confirmation.rs has no \`const ${name}: f64\` to read`);
  return Number(found[1]);
};
const confirmationSize = {
  width: confirmationConstant("WIDTH"),
  height: confirmationConstant("HEIGHT"),
};
const results = [];
await mkdir(output, { recursive: true });

/** builds both profiles' editor metadata from the real Rust view and recorded snapshots. */
function recordedViews(profile) {
  return Object.fromEntries(
    [
      "running",
      "stopped",
      "busy",
      "lost",
      "settings",
      "github",
      "tokens",
      "diagnostics",
      "diagnostics-other",
      "calm",
      "no-agent",
      "build-failed",
      "restart-limit",
      "settings-no-entry",
      ...Object.entries(contextLineStates)
        .filter(([, spec]) => (spec.profiles ?? [profile]).includes(profile))
        .map(([name]) => name),
      ...Object.keys(labelStates),
      ...(profile === "axmc" ? ["settings-cannot-replace"] : []),
    ].map((state) => {
      const mac = profile === "axmc";
      const fixture =
        {
          calm: mac ? "on_demand_mac" : "on_demand",
          stopped: "stopped_by_you",
          busy: "resuming",
          settings: "running_lifecycle",
          "settings-no-entry": "running_lifecycle",
          "settings-cannot-replace": "running_lifecycle",
          diagnostics: "diagnostics",
          "diagnostics-other": "diagnostics_other_cases",
          "build-failed": "build_failed",
          "restart-limit": "stopped_restart_limit",
          ...Object.fromEntries(
            Object.entries(contextLineStates).map(([name, spec]) => [
              name,
              spec.fixture,
            ]),
          ),
          ...Object.fromEntries(
            Object.entries(labelStates).map(([name, spec]) => [
              name,
              spec.fixture(mac),
            ]),
          ),
        }[state] ?? "running";
      const settingsOptions = [
        "--agent-offers-editor",
        "--app-version",
        "0.4.0",
        ...(mac ? ["--host", "macos"] : []),
      ];
      const options =
        {
          lost: ["--connection", "dropped", "--keep-snapshot"],
          // the app is at 0.4.0 and the recorded agent at 0.1.0, so the agent's version shows
          settings: settingsOptions,
          "settings-no-entry": [...settingsOptions, "--update", "no-entry"],
          "settings-cannot-replace": [
            ...settingsOptions,
            "--update",
            "failed-cannot-replace",
          ],
          github: [
            "--github",
            "crates/view/tests/fixtures/github/running.json",
          ],
          // running with the budget line and no message but the Windows fixture's listener items; the
          // Mac draws its own words and its second golden VM block, the golden macOS VM
          calm: [
            "--github",
            "crates/view/tests/fixtures/github/running.json",
            ...(mac ? ["--host", "macos", "--golden-macos-vm"] : []),
          ],
          // the full window that sends the reader to the log folder, in each host's words
          "no-agent": [
            "--connection",
            "no-agent",
            ...(mac ? ["--host", "macos"] : []),
          ],
          // a banner whose link sits beside its action, and one whose link stands alone
          "build-failed": mac ? ["--host", "macos"] : [],
          "restart-limit": mac ? ["--host", "macos"] : [],
          ...Object.fromEntries(
            Object.entries(contextLineStates).map(([name, spec]) => [
              name,
              [
                ...(spec.options?.(mac) ?? []),
                ...(mac ? ["--host", "macos"] : []),
              ],
            ]),
          ),
          ...Object.fromEntries(
            Object.keys(labelStates).map((name) => [
              name,
              [
                ...labelOptions(name, profile),
                ...(mac ? ["--host", "macos"] : []),
              ],
            ]),
          ),
          // one token form with its error and one removal question, beside a plain row
          tokens: [
            "--editing",
            "owner/docs",
            "--removing",
            "owner/app",
            "--result",
            "owner/docs=refused:Nope",
          ],
        }[state] ?? [];
      return [
        state,
        JSON.parse(
          execFileSync(
            "cargo",
            [
              "run",
              "--locked",
              "--quiet",
              "-p",
              "marshal-view",
              "--example",
              "dump_view",
              "--",
              `crates/view/tests/fixtures/${fixture}.json`,
              "--editor-profile",
              profile,
              ...options,
            ],
            { cwd: path.join(root, "app"), encoding: "utf8" },
          ),
        ),
      ];
    }),
  );
}

const views = { axpc: recordedViews("axpc"), axmc: recordedViews("axmc") };
// the region at its worst is a stand-in for what the view will give once every kind of item is
// built, laid over the running state
const worstCase = "region-worst-case";
for (const profile of ["axpc", "axmc"]) {
  views[profile][worstCase] = structuredClone(views[profile].running);
  views[profile][worstCase].window.body.region = worstCaseRegion(profile);
}
const browser = await chromium.launch({
  headless: true,
  executablePath: path.join(
    root,
    `app/target/render/browser-${pin.version}/chrome-headless-shell-linux64/chrome-headless-shell`,
  ),
});
assert.equal(browser.version(), pin.version);

/** routes only bundled files on a reserved origin; no server or external request is needed. */
async function open({
  profile,
  width,
  theme,
  forcedColors,
  scenario,
  mutation = null,
}) {
  const confirmation = scenario === "confirmation";
  const context = await browser.newContext({
    viewport: confirmation ? confirmationSize : { width, height: 680 },
    colorScheme: theme,
    forcedColors,
    userAgent: profile === "axmc" ? macUserAgent : undefined,
  });
  const page = await context.newPage();
  const failures = [];
  page.on("pageerror", (error) => failures.push(String(error)));
  page.on("console", (message) => {
    if (message.type() === "error") failures.push(message.text());
  });
  await page.route("**/*", async (route) => {
    const url = new URL(route.request().url());
    const file = path.resolve(
      frontend,
      `.${url.pathname === "/" ? "/index.html" : url.pathname}`,
    );
    const type = {
      ".html": "text/html",
      ".js": "text/javascript",
      ".css": "text/css",
      ".woff2": "font/woff2",
    }[path.extname(file)];
    if (
      url.origin !== "http://marshal-render.invalid" ||
      !file.startsWith(`${frontend}/`) ||
      !type
    ) {
      failures.push(`Unexpected resource: ${url}`);
      return route.abort();
    }
    let body = await readFile(file);
    if (file.endsWith("main.css") && mutation)
      body = Buffer.concat([body, Buffer.from(mutation)]);
    await route.fulfill({
      body,
      contentType: type,
      headers: file.endsWith(".html")
        ? { "Content-Security-Policy": policy }
        : {},
    });
  });
  await page.addInitScript(bridge, { views: views[profile], scenario });
  await page.goto(
    `http://marshal-render.invalid/${confirmation ? "confirmation.html" : ""}`,
  );
  await (
    confirmation
      ? page.locator(".dialog")
      : contextLineStates[scenario]?.ready === "line"
        ? page.locator(".header .summary .description", {
            hasText: contextLineStates[scenario].line[profile],
          })
        : key(
            page,
            ["unusable", "missing", "too-large"].includes(scenario)
              ? "read-config"
              : scenario === "tokens"
                ? "tab:tokens"
                : logFolderStates[scenario]
                  ? logFolderStates[scenario].link
                  : "edit-pool:0",
          )
  ).waitFor();
  await page.evaluate(() => document.fonts.ready);
  // the page marks the root on the Mac's web view only, which the user agent stands in for
  assert.equal(
    await page.evaluate(() => document.documentElement.dataset.platform),
    profile === "axmc" ? "macos" : undefined,
    `${profile}: the root's data-platform is not the host's`,
  );
  return { page, context, failures };
}

/**
 * opens a state and runs `steps` on it; a failure names the state by `label`, with a
 * screenshot of the page as it failed, and the context closes either way.
 */
async function inState(label, options, steps) {
  const { page, context, failures } = await open(options);
  try {
    await steps({ page, failures });
  } catch (error) {
    await page.screenshot({ path: path.join(output, `${label}-failure.png`) });
    throw new Error(label, { cause: error });
  } finally {
    await context.close();
  }
}

/** screenshots the state, files its measurements under `label` and checks the page raised nothing. */
async function record(page, failures, label, measured) {
  // the card on every list window a state is filed for is the view's, whichever state the page
  // is in; the editor's review flows below check it with the review card shown
  await imageCardIsDrawn(page);
  await page.screenshot({ path: path.join(output, `${label}.png`) });
  results.push({ label, ...measured });
  assert.deepEqual(failures, [], `${label}: page or policy failure`);
}

/** brings a view that the editor scenarios do not enter to the part of it the check measures. */
async function reach(page, scenario) {
  if (scenario.startsWith("settings")) {
    await enter(page, "edit");
    await key(page, "tab:settings").click();
  } else if (scenario === "tokens") {
    await key(page, "tab:tokens").click();
    await key(page, "confirm-remove:owner/app").waitFor();
    assert.equal(await page.locator(".token-row").count(), 3);
    assert.equal(await key(page, "field:owner/docs").count(), 1);
    assert.equal(await page.locator(".field-error").count(), 1);
  } else if (scenario.startsWith("diagnostics")) {
    assert.ok(await page.locator(".diagnostic .m svg").count());
    // only the first fixture holds items without a problem, which draw the dot
    if (scenario === "diagnostics")
      assert.ok(await page.locator(".diagnostic .dot").count());
  } else if (scenario === "github") {
    assert.equal(await page.locator(".run-link").count(), 1);
  } else if (scenario === "no-agent") {
    // the one message in place of the list: its action, and its link beside it
    assert.equal(await page.locator(".full").count(), 1);
    assert.equal(await page.locator(".scroller").count(), 0);
    assert.equal(await page.locator(".region").count(), 0);
    assert.equal(await messagesRegions(page).count(), 0);
    assert.equal(await page.locator(".full-actions .button").count(), 1);
    assert.equal(await page.locator(".full-actions .log-link").count(), 1);
  } else if (logFolderStates[scenario]?.banner) {
    const banners = logFolderStates[scenario].banners ?? 1;
    assert.equal(await messagesRegions(page).count(), 1);
    assert.equal(
      await messagesRegions(page).locator(".banner").count(),
      banners,
    );
    assert.equal(await page.locator(".banner").count(), banners);
    // the one link that opens the log folder, whatever other links the items beside it have
    assert.equal(
      await page
        .locator('.banner-actions .log-link[data-key$=":log_folder"]')
        .count(),
      1,
    );
    assert.equal(
      await page.locator(".banner-actions .button").count(),
      scenario === "build-failed" ? 1 : 0,
    );
  } else if (scenario === worstCase) {
    assert.equal(await messagesRegions(page).count(), 1);
  } else if (scenario === "stop-dialog") {
    // the question the window puts in its own layer, over the page, opened from the keyboard
    // so that the focus it moves to Cancel is a focus the page draws
    await key(page, "stop_all").focus();
    await page.keyboard.press("Enter");
    await page.locator("#layer .dialog").waitFor();
    assert.equal(await page.locator("#app .dialog").count(), 0);
  } else if (
    !["calm", "confirmation"].includes(scenario) &&
    !contextLineStates[scenario] &&
    !labelStates[scenario]
  )
    await enter(page, scenario);
}

/** reaches the named state by the page's own controls, not by replacing its DOM. */
async function enter(page, scenario) {
  if (["default", "unusable", "missing", "too-large"].includes(scenario))
    return;
  if (scenario === "host") {
    await key(page, "host-settings").click();
    const budget = key(page, "config-field:host:budget.disk_gb");
    await (
      (await budget.count())
        ? budget
        : key(page, "config-field:host:image_name")
    ).focus();
    return;
  }
  await key(page, "edit-pool:0").click();
  if (["invalid", "omitted"].includes(scenario)) {
    await key(
      page,
      `config-field:0:${scenario === "invalid" ? "runners" : "labels"}`,
    ).focus();
    return;
  }
  await key(page, "config-field:0:labels").fill("linux\nx64\nchanged");
  if (scenario === "refused")
    await key(page, "config-field:0:runners").fill("80");
  if (["lost", "busy"].includes(scenario)) {
    await page.evaluate((state) => window.__fixture.emit(state), scenario);
    return;
  }
  if (scenario === "edit") return;
  if (["review-tokens", "removing"].includes(scenario)) {
    await key(page, "edit-pool:2").click();
    await key(page, "remove-pool:2").click();
  }
  if (scenario === "removing") return;
  await key(page, "check-config").click();
  if (scenario === "checking") {
    assert.equal(
      await key(page, "check-config").getAttribute("aria-disabled"),
      "true",
    );
    return;
  }
  if (["refused", "changed"].includes(scenario)) {
    await page.locator(".config-notice").scrollIntoViewIfNeeded();
    return;
  }
  await key(page, "cancel-config").waitFor({ state: "visible" });
  assert.equal(await active(page), "cancel-config");
  if (["applied", "unwritable"].includes(scenario)) {
    await page.evaluate(() => {
      window.__fixture.holdWrite = true;
    });
    await page.mouse.move(0, 0);
    await key(page, "confirm-config").focus();
    await page.keyboard.press("Enter");
    await page.waitForFunction(() => window.__fixture.release);
    assert.equal(await active(page), "confirm-config");
    await page.evaluate(() => window.__fixture.release());
    await key(page, "cancel-config").waitFor({ state: "detached" });
    await page.waitForFunction(() =>
      /Saved|unapplied changes are kept/.test(
        document.querySelector(".config-notice")?.textContent,
      ),
    );
    assert.equal(await active(page), "confirm-config");
    assert.equal(await key(page, "confirm-config").innerText(), "Done");
    assert.equal(await key(page, "confirm-config").count(), 1);
    if (scenario === "unwritable") {
      assert.match(
        await page.locator(".config-notice").innerText(),
        /access_refused/,
      );
      assert.equal(
        await key(page, "config-field:0:labels").inputValue(),
        "linux\nx64\nchanged",
      );
      assert.equal(
        await page.evaluate(
          () =>
            window.__fixture.calls.filter(
              (call) => call.request?.check === false,
            ).length,
        ),
        1,
      );
    }
  }
}

/** checks keyboard tooltips on each field kind without replacing its problem description. */
async function lockedTooltips(page, label) {
  for (const name of ["name", "labels", "diagnostics"]) {
    const field = key(page, `config-field:0:${name}`);
    await field.scrollIntoViewIfNeeded();
    const before = await field.getAttribute("aria-describedby");
    await page.mouse.move(0, 0);
    await page.keyboard.press("Tab");
    await field.focus();
    assert.equal(
      await field.evaluate((element) => element.matches(":focus-visible")),
      true,
    );
    assert.match(
      await page.getByRole("tooltip").innerText(),
      /Finish or cancel/,
    );
    await geometryAndContrast(page);
    await page.screenshot({
      path: path.join(output, `${label}-${name}-tooltip.png`),
    });
    await page.keyboard.press("Escape");
    assert.equal(await page.getByRole("tooltip").count(), 0);
    assert.equal(await field.getAttribute("aria-describedby"), before);
    await field.blur();
    await field.hover();
    assert.match(
      await page.getByRole("tooltip").innerText(),
      /Finish or cancel/,
    );
    await page.keyboard.press("Escape");
    await page.mouse.move(0, 0);
  }
  await key(page, "cancel-config").focus();
}

/** the opt-in choice cannot change while confirmation waits for the agent. */
async function waitingTokenChoice(page, label) {
  await page.evaluate(() => {
    window.__fixture.hold = true;
  });
  await key(page, "confirm-config").click();
  const choice = key(page, "release-token:owner/site");
  assert.equal(await choice.getAttribute("aria-disabled"), "true");
  await page.mouse.move(0, 0);
  await page.keyboard.press("Tab");
  await choice.focus();
  await page.keyboard.press("Space");
  assert.equal(await choice.isChecked(), false);
  const client = await page.context().newCDPSession(page);
  const { nodes } = await client.send("Accessibility.getFullAXTree");
  const checkbox = nodes.find((node) => node.role?.value === "checkbox");
  assert.match(
    checkbox.name.value,
    /^Also remove the stored token for owner\/site\./,
  );
  assert.equal(checkbox.description.value, "Waiting for the agent's answer.");
  await client.detach();
  assert.equal(
    await page.getByRole("tooltip").innerText(),
    checkbox.description.value,
  );
  await imageCardIsDrawn(page);
  const geometry = await geometryAndContrast(page);
  await page.screenshot({ path: path.join(output, `${label}-waiting.png`) });
  await page.keyboard.press("Escape");
  assert.equal(await page.getByRole("tooltip").count(), 0);
  await choice.blur();
  await choice.hover();
  assert.equal(
    await page.getByRole("tooltip").innerText(),
    checkbox.description.value,
  );
  await page.keyboard.press("Escape");
  return { label: `${label}-waiting`, ...geometry };
}

/**
 * where the "Marshal" group's paths (the rows `indices`) break: a line may start only after
 * a `\` or a `/`, never at a hyphen. Returns how many lines each path takes.
 */
async function pathBreaks(page, indices) {
  const found = await page.evaluate((indices) => {
    const breaks = [];
    const lines = [];
    for (const index of indices) {
      const value = document
        .querySelectorAll(".set-fact")
        [index].querySelector(".set-value > span");
      const walker = document.createTreeWalker(value, NodeFilter.SHOW_TEXT);
      let before = null;
      let tops = new Set();
      for (let node = walker.nextNode(); node; node = walker.nextNode())
        for (let at = 0; at < node.length; at++) {
          const range = document.createRange();
          range.setStart(node, at);
          range.setEnd(node, at + 1);
          const rect = range.getClientRects()[0];
          if (!rect) continue;
          tops.add(Math.round(rect.top));
          if (
            before &&
            rect.top > before.top + 2 &&
            !"\\/".includes(before.character)
          )
            breaks.push(
              `${value.textContent.slice(0, at + 1)}: broke after ${before.character}`,
            );
          before = { character: node.data[at], top: rect.top };
        }
      lines.push(tops.size);
    }
    return { breaks, lines };
  }, indices);
  assert.deepEqual(
    found.breaks,
    [],
    "a path broke where it is not after a separator",
  );
  return found.lines;
}

/**
 * the "Marshal" group while the editor holds a draft: its rows are the view's, and its button
 * stays enabled and calls `open_log_folder`. A failure opens the dialog, and OK gives focus
 * back to the button with the draft kept. A path wraps only after a separator. It measures
 * at the top of the list, so the hit-area check always has the settings' labels in view.
 */
async function marshalWhileEditing(page, label, group, width, profile) {
  const rows = page.locator(".set-fact");
  assert.equal(await rows.count(), group.rows.length, `${label}: rows`);
  assert.equal(
    await page.getByRole("group", { name: group.title, exact: true }).count(),
    1,
    `${label}: the group's name`,
  );
  for (const [index, row] of group.rows.entries()) {
    assert.equal(await rows.nth(index).locator("dt").innerText(), row.term);
    assert.equal(
      await rows.nth(index).locator("dd").innerText(),
      [row.value, row.note, ...row.after, row.button?.label]
        .filter(Boolean)
        .join("\n"),
      `${label}: the ${row.term} row`,
    );
  }
  const paths = group.rows.flatMap((row, index) => (row.path ? [index] : []));
  const lines = await pathBreaks(page, paths);
  const notices = group.rows.findIndex((row) => row.term === "Licence notices");
  if (width === 480)
    assert.ok(
      lines[paths.indexOf(notices)] > 1,
      `${label}: the notices path does not wrap at ${width} px, so no break was checked`,
    );
  const { button } = group.rows.find((row) => row.button);
  const control = key(page, `marshal:${button.opens}`);
  await control.scrollIntoViewIfNeeded();
  assert.equal(await control.getAttribute("aria-disabled"), null);
  assert.equal(await control.isEnabled(), true);
  assert.equal(await control.innerText(), button.label);
  await page.mouse.move(0, 0);
  await page.keyboard.press("Tab");
  await control.focus();
  assert.equal(await active(page), `marshal:${button.opens}`);
  assert.equal(
    await control.evaluate((element) => element.matches(":focus-visible")),
    true,
  );
  await page.keyboard.press("Enter");
  assert.deepEqual(await openLogFolderCalls(page), [
    { command: "open_log_folder" },
  ]);
  assert.equal(await page.locator(".notice").count(), 0);
  const measure = async (name) => {
    await page.screenshot({ path: path.join(output, `${label}-${name}.png`) });
    await key(page, "scroller").evaluate((element) => {
      element.scrollTop = 0;
    });
    assert.equal(await active(page), `marshal:${button.opens}`);
    const measured = await geometryAndContrast(page);
    assert.notEqual(
      measured.focusContrast,
      null,
      `${label}: no focus measured`,
    );
    return measured;
  };
  const geometry = await measure("marshal");
  const refusal = logFolderRefusal(
    profile,
    group.rows.find((row) => row.button).value,
  );
  await pressWhileFailing(page, refusal);
  // the dialog over the page, with the button it came from behind it, drawn and measured
  await logFolderDialog(page, { title: logFolderTitle, body: refusal });
  await page.screenshot({
    path: path.join(output, `${label}-marshal-dialog.png`),
  });
  const dialog = await geometryAndContrast(page);
  assert.notEqual(dialog.focusContrast, null, `${label}: no focus on OK`);
  await closeLogFolderDialog(page, `marshal:${button.opens}`);
  assert.equal(
    await key(page, "config-field:0:labels").inputValue(),
    "linux\nx64\nchanged",
    `${label}: the draft was lost`,
  );
  assert.equal((await openLogFolderCalls(page)).length, 2);
  await measure("marshal-failed");
  return {
    marshalFocusContrast: geometry.focusContrast,
    marshalDialogFocusContrast: dialog.focusContrast,
  };
}

/** the Settings tab while the editor holds a draft: every checkbox is explained, focusable and inert. */
async function settingsWhileEditing(
  page,
  label,
  rows,
  marshal,
  width,
  profile,
) {
  await enter(page, "edit");
  await key(page, "tab:settings").click();
  assert.equal(
    await key(page, "tab:settings").getAttribute("aria-selected"),
    "true",
  );
  assert.equal(
    await key(page, "config-field:0:labels").inputValue(),
    "linux\nx64\nchanged",
  );
  await page.mouse.move(0, 0);
  for (const [index, row] of rows.entries()) {
    const box = key(page, `setting:${row.key}`);
    await box.scrollIntoViewIfNeeded();
    assert.equal(await box.getAttribute("aria-disabled"), "true");
    assert.equal(await box.isChecked(), row.checked);
    await page.mouse.move(0, 0);
    await page.keyboard.press("Tab");
    await box.focus();
    assert.equal(await active(page), `setting:${row.key}`);
    assert.equal(
      await box.evaluate((element) => element.matches(":focus-visible")),
      true,
    );
    assert.equal(await page.getByRole("tooltip").innerText(), editingReason);
    if (index === 0 || index === rows.length - 1) {
      await geometryAndContrast(page);
      await page.screenshot({
        path: path.join(output, `${label}-${row.key}-focus.png`),
      });
    }
    await page.keyboard.press("Space");
    await box.dispatchEvent("click");
    assert.equal(await box.isChecked(), row.checked);
    await page.keyboard.press("Escape");
    assert.equal(await page.getByRole("tooltip").count(), 0);
  }
  assert.equal(
    await page.evaluate(() =>
      window.__fixture.calls.some((call) => call.command === "set_setting"),
    ),
    false,
  );
  await page.mouse.move(0, 0);
  await imageCardIsDrawn(page);
  const geometry = await geometryAndContrast(page);
  const tree = await settingsAccessibility(page, rows, editingReason);
  await page.screenshot({ path: path.join(output, `${label}.png`) });
  const focus = await marshalWhileEditing(page, label, marshal, width, profile);
  return { label, ...geometry, ...tree, ...focus };
}

try {
  for (const width of [880, 480]) {
    for (const action of ["check-config", "reload-config"])
      for (const refusal of ["refuseCheck", "refuseWrite"]) {
        const label = `axpc-${action}-${refusal}-${width}-light-none`;
        const { page, context, failures } = await open({
          profile: "axpc",
          width,
          theme: "light",
          forcedColors: "none",
          scenario: "edit",
        });
        try {
          if (action === "check-config") await enter(page, "edit");
          await key(page, action).click();
          await key(page, "cancel-config").waitFor({ state: "visible" });
          await page.evaluate((name) => {
            window.__fixture[name] = true;
          }, refusal);
          await page.mouse.move(0, 0);
          await key(page, "confirm-config").focus();
          await page.keyboard.press("Enter");
          await page.waitForFunction(() =>
            document
              .querySelector(".config-notice")
              ?.textContent.includes("unapplied changes are kept"),
          );
          assert.equal(await active(page), "confirm-config");
          assert.equal(await key(page, "confirm-config").innerText(), "Done");
          assert.match(
            await page.locator(".config-review").innerText(),
            /Configuration not applied/,
          );
          assert.equal(
            await page.evaluate(
              () =>
                window.__fixture.calls.filter(
                  (call) => call.request?.check === false,
                ).length,
            ),
            refusal === "refuseWrite" ? 1 : 0,
          );
          if (action === "check-config") {
            assert.equal(
              await key(page, "config-field:0:labels").inputValue(),
              "linux\nx64\nchanged",
            );
            if (refusal === "refuseCheck") {
              await key(page, "read-again-config").click();
              await key(page, "keep-editing").waitFor({ state: "visible" });
              await page.mouse.move(0, 0);
              await page.keyboard.press("Escape");
              assert.equal(await active(page), "read-again-config");
              assert.equal(await key(page, "confirm-config").count(), 1);
              await key(page, "confirm-config").focus();
            }
          }
          // the review card shows, and the image card is still the view's and before it
          await imageCardIsDrawn(page);
          const geometry = await geometryAndContrast(page);
          const tree = await accessibility(page);
          await page.screenshot({ path: path.join(output, `${label}.png`) });
          results.push({ label, ...geometry, ...tree });
          await page.keyboard.press("Enter");
          assert.equal(await active(page), "heading");
          assert.equal(await key(page, "confirm-config").count(), 0);
          assert.deepEqual(failures, []);
        } finally {
          await context.close();
        }
      }

    const label = `axpc-token-retry-${width}-dark-none`;
    const { page, context, failures } = await open({
      profile: "axpc",
      width,
      theme: "dark",
      forcedColors: "none",
      scenario: "review-tokens",
    });
    try {
      await enter(page, "review-tokens");
      await key(page, "release-token:owner/site").check();
      await page.evaluate(() => {
        window.__fixture.refuseRemoval = true;
      });
      await key(page, "confirm-config").click();
      await key(page, "retry-token:owner/site").waitFor({ state: "visible" });
      await page.waitForFunction(() =>
        document.querySelector(".config-notice")?.textContent.includes("Saved"),
      );
      assert.equal(
        await page.locator(".config-token-failure p").innerText(),
        "The token for owner/site was not removed. Access refused. The configuration stays saved.",
      );
      await page.evaluate(() => {
        window.__fixture.refuseRemoval = false;
        window.__fixture.holdRemoval = true;
      });
      await page.mouse.move(0, 0);
      await key(page, "retry-token:owner/site").focus();
      await page.keyboard.press("Enter");
      await page.waitForFunction(() => window.__fixture.release);
      assert.equal(await active(page), "retry-token:owner/site");
      assert.equal(
        await key(page, "retry-token:owner/site").getAttribute("aria-disabled"),
        "true",
      );
      assert.equal(
        await key(page, "add-pool").getAttribute("aria-disabled"),
        "true",
      );
      await page.keyboard.press("Enter");
      await page.keyboard.press("Space");
      await page.evaluate(() => window.__fixture.release());
      await page.waitForFunction(() =>
        document
          .querySelector(".config-token-failure")
          ?.textContent.includes("was removed"),
      );
      assert.equal(await active(page), "retry-token:owner/site");
      assert.equal(
        await key(page, "retry-token:owner/site").innerText(),
        "Removed",
      );
      await page.keyboard.press("Enter");
      await page.keyboard.press("Space");
      assert.deepEqual(
        await page.evaluate(() => ({
          writes: window.__fixture.calls.filter(
            (call) => call.request?.check === false,
          ).length,
          removals: window.__fixture.calls.filter(
            (call) => call.request?.kind === "remove_released_token",
          ).length,
        })),
        { writes: 1, removals: 2 },
      );
      await imageCardIsDrawn(page);
      const geometry = await geometryAndContrast(page);
      await page.screenshot({ path: path.join(output, `${label}.png`) });
      results.push({ label, ...geometry });
      assert.deepEqual(failures, []);
    } finally {
      await context.close();
    }

    const reusedLabel = `axpc-token-reused-${width}-light-none`;
    const reused = await open({
      profile: "axpc",
      width,
      theme: "light",
      forcedColors: "none",
      scenario: "review-tokens",
    });
    try {
      const page = reused.page;
      const retry = key(page, "retry-token:owner/site");
      const removals = () =>
        page.evaluate(
          () =>
            window.__fixture.calls.filter(
              (call) => call.request?.kind === "remove_released_token",
            ).length,
        );
      await enter(page, "review-tokens");
      await key(page, "release-token:owner/site").check();
      await page.evaluate(() => {
        window.__fixture.refuseRemoval = true;
      });
      await key(page, "confirm-config").click();
      await page.waitForFunction(() =>
        document.querySelector(".config-notice")?.textContent.includes("Saved"),
      );
      assert.equal(await retry.innerText(), "Try Again");
      assert.equal(await removals(), 1);
      await key(page, "add-pool").click();
      await page
        .locator('[data-key^="config-field:"][data-key$=":name"]')
        .fill("returned");
      await page
        .locator('[data-key^="config-field:"][data-key$=":repository"]')
        .fill("Owner/Site");
      await key(page, "check-config").click();
      await key(page, "cancel-config").waitFor({ state: "visible" });
      assert.equal(await retry.getAttribute("aria-disabled"), "true");
      await page.evaluate(() => {
        window.__fixture.holdWrite = true;
      });
      await key(page, "confirm-config").click();
      await page.waitForFunction(() => window.__fixture.release);
      await retry.focus();
      assert.equal(await retry.getAttribute("aria-disabled"), "true");
      await page.keyboard.press("Enter");
      await page.keyboard.press("Space");
      await retry.dispatchEvent("click");
      assert.equal(await removals(), 1);
      await geometryAndContrast(page);
      await page.screenshot({
        path: path.join(output, `${reusedLabel}-waiting.png`),
      });
      await page.evaluate(() => window.__fixture.release());
      await page.waitForFunction(
        () =>
          document.querySelector('[data-key="retry-token:owner/site"]')
            ?.textContent === "Cancelled",
      );
      assert.equal(await active(page), "retry-token:owner/site");
      assert.equal(await retry.getAttribute("aria-disabled"), "true");
      assert.ok(await retry.getAttribute("aria-describedby"));
      await page.keyboard.press("Enter");
      await page.keyboard.press("Space");
      await retry.dispatchEvent("click");
      assert.equal(await removals(), 1);
      await page.keyboard.press("Escape");
      await page.mouse.move(0, 0);
      await imageCardIsDrawn(page);
      const geometry = await geometryAndContrast(page);
      const tree = await accessibility(page);
      await page.screenshot({ path: path.join(output, `${reusedLabel}.png`) });
      results.push({ label: reusedLabel, ...geometry, ...tree });
      assert.deepEqual(reused.failures, []);
    } finally {
      await reused.context.close();
    }
  }

  for (const profile of ["axpc", "axmc"])
    for (const width of [880, 480])
      for (const theme of ["light", "dark"])
        for (const forcedColors of ["none", "active"])
          for (const scenario of scenarios) {
            const label = `${profile}-${scenario}-${width}-${theme}-${forcedColors}`;
            await inState(
              label,
              {
                profile,
                width,
                theme,
                forcedColors,
                scenario,
              },
              async ({ page, failures }) => {
                await enter(page, scenario);
                await page.mouse.move(0, 0);
                if (["missing", "unusable", "too-large"].includes(scenario)) {
                  const explanation = await page
                    .locator(".config-notice p.config-error")
                    .first()
                    .innerText();
                  assert.equal(
                    await page
                      .locator(".scroller p")
                      .filter({ hasText: explanation })
                      .count(),
                    1,
                  );
                  const host = key(page, "host-settings");
                  assert.equal(
                    await host.getAttribute("aria-disabled"),
                    "true",
                  );
                  await page.keyboard.press("Tab");
                  await host.focus();
                  const reason = await page.getByRole("tooltip").innerText();
                  assert.match(reason, /text editor/);
                  const description =
                    await host.getAttribute("aria-describedby");
                  assert.equal(
                    await page
                      .locator(`[id=${JSON.stringify(description)}]`)
                      .innerText(),
                    reason,
                  );
                  await page.keyboard.press("Enter");
                  await page.keyboard.press("Space");
                  assert.equal(await host.innerText(), "Edit Host Settings");
                  assert.equal(
                    await page
                      .getByRole("region", { name: "Host settings" })
                      .count(),
                    0,
                  );
                  await page.keyboard.press("Escape");
                  assert.equal(await page.getByRole("tooltip").count(), 0);
                }
                if (scenario === "review") await lockedTooltips(page, label);
                await imageCardIsDrawn(page);
                const geometry = await geometryAndContrast(page);
                const tree = await accessibility(page);
                assert.deepEqual(
                  failures,
                  [],
                  `${label}: page or policy failure`,
                );
                await page.screenshot({
                  path: path.join(output, `${label}.png`),
                });
                results.push({ label, ...geometry, ...tree });
                if (
                  scenario === "removing" &&
                  profile === "axpc" &&
                  width === 480 &&
                  theme === "light" &&
                  forcedColors === "none"
                ) {
                  await page
                    .locator(".config-removed h2")
                    .evaluate((element) =>
                      element.setAttribute("role", "presentation"),
                    );
                  await assert.rejects(
                    accessibility(page),
                    /pool missing its heading role: site/,
                  );
                }
                if (scenario === "applied") {
                  await page.keyboard.press("Enter");
                  assert.equal(await active(page), "heading");
                  assert.equal(await key(page, "confirm-config").count(), 0);
                }
                if (scenario === "review-tokens") {
                  results.push(await waitingTokenChoice(page, label));
                  assert.deepEqual(
                    failures,
                    [],
                    `${label}: pending review failure`,
                  );
                }
              },
            );
          }

  // the recorded Settings view on each host, in that host's words: the Mac's notices path
  // is longer and carries the Finder note
  const held = Object.fromEntries(
    ["axpc", "axmc"].map((profile) => {
      const { settings } = views[profile].settings.window.body;
      const settingsRows = settings.groups
        .flatMap((group) => group.rows)
        .map(({ key: name, label, checked }) => ({
          key: name,
          label,
          checked,
        }));
      assert.ok(
        settingsRows.length > 0,
        `${profile}: the view lists no settings`,
      );
      // the recorded agent runs another version than the app the view was drawn for
      assert.ok(
        settings.marshal.rows[0].note,
        `${profile}: the view names no agent version`,
      );
      return [profile, { settingsRows, marshalGroup: settings.marshal }];
    }),
  );
  for (const width of [880, 480])
    for (const theme of ["light", "dark"])
      for (const [profile, forcedColors] of [
        ["axpc", "none"],
        ["axpc", "active"],
        ["axmc", "none"],
        ["axmc", "active"],
      ]) {
        const { settingsRows, marshalGroup } = held[profile];
        const label = `${profile}-settings-held-${width}-${theme}-${forcedColors}`;
        await inState(
          label,
          {
            profile,
            width,
            theme,
            forcedColors,
            scenario: "settings",
          },
          async ({ page, failures }) => {
            results.push(
              await settingsWhileEditing(
                page,
                label,
                settingsRows,
                marshalGroup,
                width,
                profile,
              ),
            );
            assert.deepEqual(failures, [], `${label}: page or policy failure`);
            if (
              profile === "axpc" &&
              width === 480 &&
              theme === "light" &&
              forcedColors === "none"
            ) {
              // a checkbox whose description lost the reason must fail the check
              await key(page, `setting:${settingsRows[0].key}`).evaluate(
                (element) => element.removeAttribute("aria-describedby"),
              );
              await assert.rejects(
                settingsAccessibility(page, settingsRows, editingReason),
                /lost its reason/,
              );
              // a path flattened to plain text breaks at a hyphen where it wraps
              const notices = marshalGroup.rows.findIndex(
                (row) => row.term === "Licence notices",
              );
              await page
                .locator(".set-fact")
                .nth(notices)
                .locator(".set-value > span")
                .evaluate((element) => {
                  element.textContent = element.textContent;
                });
              await assert.rejects(
                pathBreaks(page, [notices]),
                /not after a separator/,
              );
            }
          },
        );
      }

  // the Updates row in its longest states, the second a Mac state: its lines and a wrapped
  // row at 480 px, measured at the top of the list and pictured with the row in view. The
  // region above it draws the states' update items as well, which these states do not assert
  for (const [scenario, profiles] of [
    ["settings-no-entry", ["axpc", "axmc"]],
    ["settings-cannot-replace", ["axmc"]],
  ])
    for (const profile of profiles)
      for (const width of [880, 480])
        for (const theme of ["light", "dark"])
          for (const forcedColors of ["none", "active"]) {
            const label = `${profile}-${scenario}-${width}-${theme}-${forcedColors}`;
            const row =
              views[profile][scenario].window.body.settings.marshal.rows[1];
            assert.equal(row.term, "Updates", `${label}: the view's row`);
            // the no-entry state is the one that carries a recorded failure
            if (scenario === "settings-no-entry")
              assert.equal(
                row.after.length,
                1,
                `${label}: the recorded failure`,
              );
            await inState(
              label,
              { profile, width, theme, forcedColors, scenario },
              async ({ page, failures }) => {
                await reach(page, scenario);
                await page.mouse.move(0, 0);
                const fact = page.locator(".set-fact").nth(1);
                const lines = fact.locator("dd > span");
                assert.deepEqual(
                  await lines.allInnerTexts(),
                  [row.value, row.note, ...row.after],
                  `${label}: the row's lines`,
                );
                if (width === 480) {
                  const wraps = await lines.evaluateAll((spans) =>
                    spans.some((span) => {
                      const range = document.createRange();
                      range.selectNodeContents(span);
                      const tops = [...range.getClientRects()].map((rect) =>
                        Math.round(rect.top),
                      );
                      return new Set(tops).size > 1;
                    }),
                  );
                  assert.ok(wraps, `${label}: no line wraps at ${width} px`);
                }
                const geometry = await geometryAndContrast(page);
                await fact.scrollIntoViewIfNeeded();
                await record(page, failures, label, geometry);
              },
            );
          }

  // each state drawn for its header's context line: the line is the view's, and the page
  // draws it under the heading, wrapped where it does not fit
  for (const [scenario, spec] of Object.entries(contextLineStates))
    for (const profile of spec.profiles ?? ["axpc", "axmc"])
      for (const width of [880, 480])
        for (const theme of ["light", "dark"])
          for (const forcedColors of ["none", "active"]) {
            const label = `${profile}-${scenario}-${width}-${theme}-${forcedColors}`;
            assert.equal(
              views[profile][scenario].window.body.header.line,
              spec.line[profile],
              `${label}: the view's context line`,
            );
            if (spec.icon)
              assert.equal(
                views[profile][scenario].icon,
                spec.icon,
                `${label}: the view's icon`,
              );
            if (spec.messages) {
              const { state, items } =
                views[profile][scenario].window.body.region;
              assert.deepEqual(
                [
                  ...(state ? [state.kind] : []),
                  ...items.map((item) => item.kind),
                ],
                [
                  ...(spec.messages.state ? [spec.messages.state] : []),
                  ...spec.messages.items,
                ],
                `${label}: the view's messages`,
              );
            }
            if (spec.githubLines !== undefined)
              assert.equal(
                views[profile][scenario].window.footer.github.length,
                spec.githubLines,
                `${label}: the view's footer GitHub lines`,
              );
            if (spec.heading)
              assert.equal(
                views[profile][scenario].window.body.header.heading,
                spec.heading,
                `${label}: the view's heading`,
              );
            await inState(
              label,
              { profile, width, theme, forcedColors, scenario },
              async ({ page, failures }) => {
                await reach(page, scenario);
                await page.mouse.move(0, 0);
                assert.equal(
                  await page
                    .locator(".header .summary .description")
                    .innerText(),
                  spec.line[profile],
                  `${label}: the page's context line`,
                );
                if (spec.messages) {
                  await messagesAreInRegion(page, spec.messages, label);
                  await regionLook(page, {
                    count: views[profile][scenario].window.body.region.count,
                    forcedColors,
                  });
                }
                if (spec.githubLines !== undefined) {
                  assert.equal(
                    await page.locator(".footer .github-line").count(),
                    spec.githubLines,
                    `${label}: the page's footer GitHub lines`,
                  );
                  // a note about GitHub status has no button or link, whatever the other items have
                  assert.equal(
                    await messagesRegions(page)
                      .locator('.banner[data-kind^="github_"] .banner-actions')
                      .count(),
                    0,
                    `${label}: the page's buttons and links of the notes`,
                  );
                }
                if (spec.reload) {
                  await reloadButtons(page, spec.reload, label);
                  if (
                    width === 480 &&
                    theme === "light" &&
                    forcedColors === "none"
                  )
                    await reloadNamesAreChecked(page, spec.reload, label);
                }
                if (spec.heading)
                  assert.equal(
                    await page.locator(".header .summary .heading").innerText(),
                    spec.heading,
                    `${label}: the page's heading`,
                  );
                const geometry = await geometryAndContrast(page);
                const { header, lines } = await page.evaluate(() => {
                  const text = document.querySelector(
                    ".header .summary .description",
                  );
                  const range = document.createRange();
                  range.selectNodeContents(text);
                  return {
                    header: document
                      .querySelector(".header")
                      .getBoundingClientRect().height,
                    lines: new Set(
                      [...range.getClientRects()].map((rect) =>
                        Math.round(rect.top),
                      ),
                    ).size,
                  };
                });
                if (spec.counts)
                  await contextLineKeepsItsCounts(page, spec.counts);
                if (spec.twoLinesAt880 && width === 880) {
                  assert.equal(lines, 2, `${label}: the context line's lines`);
                  assert.ok(
                    header >= 122,
                    `${label}: the header takes ${header} px, at least 122`,
                  );
                }
                await record(page, failures, label, {
                  ...geometry,
                  header,
                  lines,
                });
                if (
                  spec.jump &&
                  width === 880 &&
                  theme === "light" &&
                  forcedColors === "none"
                )
                  await itemAndJump(
                    page,
                    failures,
                    views[profile][scenario].window.body.region.items.find(
                      (item) => item.kind === spec.jump && item.link,
                    ),
                    label,
                  );
              },
            );
          }

  // each state drawn for the labels line of its always-on cards: the line is the view's
  // words, a label never breaks across lines, and the line wraps between labels
  for (const [scenario, spec] of Object.entries(labelStates))
    for (const profile of ["axpc", "axmc"])
      for (const width of [880, 480])
        for (const theme of ["light", "dark"])
          for (const forcedColors of ["none", "active"]) {
            const label = `${profile}-${scenario}-${width}-${theme}-${forcedColors}`;
            await inState(
              label,
              { profile, width, theme, forcedColors, scenario },
              async ({ page, failures }) => {
                await page.mouse.move(0, 0);
                const drawn = await page.evaluate(() =>
                  Object.fromEntries(
                    [...document.querySelectorAll(".card")].map((card) => [
                      card.querySelector("h2").textContent,
                      card.querySelector(".card-labels")?.textContent ?? null,
                    ]),
                  ),
                );
                for (const [pool, line] of Object.entries(drawn))
                  assert.equal(
                    line,
                    labelsLineOf(spec.cards[profile][pool] ?? null),
                    `${label}: the line of ${pool}`,
                  );
                for (const pool of Object.keys(spec.cards[profile]))
                  assert.ok(pool in drawn, `${label}: no card of ${pool}`);
                const labels = await labelsStayWhole(page, [
                  `${overWideLabel},`,
                ]);
                // the long list, on the second card, wraps at 480 px, between labels
                if (
                  scenario === "labels-running" &&
                  profile === "axpc" &&
                  width === 480
                ) {
                  const lines = await labelsLineLines(page, 1);
                  assert.ok(lines > 1, `${label}: the long list is one line`);
                }
                // the sentence is all lead, so only a list has a tone to differ from
                if (forcedColors === "none" && labels > 0)
                  await labelsLeadIsLow(page);
                const geometry = await geometryAndContrast(page);
                await record(page, failures, label, { ...geometry, labels });
              },
            );
          }

  // views the editor scenarios do not reach: the GitHub topic puts a job, and so the
  // Open run link, on a runner row; the Tokens tab shows its rows, a form and a question
  // (hidden unless selected); the diagnostics lists carry the problem icon and the dot
  for (const [scenario, colours] of [
    ["github", ["none", "active"]],
    ["tokens", ["none", "active"]],
    ["diagnostics", ["none"]],
    ["diagnostics-other", ["none"]],
  ])
    for (const width of [880, 480])
      for (const theme of ["light", "dark"])
        for (const forcedColors of colours) {
          const label = `axpc-${scenario}-${width}-${theme}-${forcedColors}`;
          await inState(
            label,
            {
              profile: "axpc",
              width,
              theme,
              forcedColors,
              scenario,
            },
            async ({ page, failures }) => {
              await reach(page, scenario);
              await page.mouse.move(0, 0);
              const geometry = await geometryAndContrast(page);
              // the pool headings are on the Pools tab, which this view hides
              const tree = await accessibility(
                page,
                scenario === "tokens" ? [] : undefined,
              );
              await record(page, failures, label, { ...geometry, ...tree });
            },
          );
        }

  // the region at its worst on each host, a stand-in for the items later parts add: every
  // size and colour check holds with the most it can hold, no height is asserted, and the
  // heights of the region are printed for the pull request's description
  for (const profile of ["axpc", "axmc"]) {
    const region = views[profile][worstCase].window.body.region;
    const messages = [region.state, ...region.items];
    assert.equal(
      region.items.length,
      profile === "axmc" ? 14 : 12,
      `${profile}: the stand-in's items`,
    );
    assert.deepEqual(
      region.count.split(" · ").map((part) => Number.parseInt(part, 10)),
      ["error", "warning", "neutral"].map(
        (tone) => messages.filter((message) => message.tone === tone).length,
      ),
      `${profile}: the stand-in's count`,
    );
    for (const width of [880, 480])
      for (const theme of ["light", "dark"])
        for (const forcedColors of ["none", "active"]) {
          const label = `${profile}-${worstCase}-${width}-${theme}-${forcedColors}`;
          await inState(
            label,
            { profile, width, theme, forcedColors, scenario: worstCase },
            async ({ page, failures }) => {
              await reach(page, worstCase);
              await messagesAreInRegion(
                page,
                {
                  state: region.state.kind,
                  items: region.items.map((item) => item.kind),
                },
                label,
              );
              await page.mouse.move(0, 0);
              const look = await regionLook(page, {
                count: region.count,
                forcedColors,
              });
              const geometry = await geometryAndContrast(page);
              const tree = await accessibility(page);
              if (theme === "light" && forcedColors === "none")
                console.log(
                  `Messages region, worst case, ${profile} at ${width} px: ${look.regionHeight} px high`,
                );
              await record(page, failures, label, {
                ...geometry,
                ...tree,
                ...look,
              });
            },
          );
        }
  }

  // each message that names the log folder, on each host: its link is drawn and measured
  // with the rest of the page, and Enter on it fails as the app's command can, which opens
  // the dialog that says it, over the page and with nothing in the live region or a notice
  // line; the Windows host's failure is that the folder did not open, the Mac's that it is
  // not there. OK closes it, and focus is back on the link
  for (const [scenario, spec] of Object.entries(logFolderStates))
    for (const profile of ["axpc", "axmc"]) {
      const body = views[profile][scenario].window.body;
      const links = (
        body.region ? [body.region.state, ...body.region.items] : [body]
      )
        .filter(Boolean)
        .filter((message) => !spec.banner || message.kind === spec.banner)
        .map((message) => message.link);
      assert.deepEqual(
        links.map((link) => link?.label),
        ["Open Log Folder"],
        `${profile} ${scenario}: the view's link`,
      );
      if (spec.line)
        assert.equal(
          body.header.line,
          spec.line[profile],
          `${profile} ${scenario}: the view's context line`,
        );
      // each host's words name its own folder, in the message and in the failure
      const folder = {
        axpc: "%LOCALAPPDATA%\\marshal\\logs\\",
        axmc: "~/Library/Logs/marshal/",
      }[profile];
      const failure =
        profile === "axpc"
          ? logFolderRefusal(profile, folder)
          : logFolderMissing(folder);
      for (const width of [880, 480])
        for (const theme of ["light", "dark"])
          for (const forcedColors of ["none", "active"]) {
            const label = `${profile}-${scenario}-${width}-${theme}-${forcedColors}`;
            await inState(
              label,
              { profile, width, theme, forcedColors, scenario },
              async ({ page, failures }) => {
                await reach(page, scenario);
                assert.ok(
                  (await page.locator(spec.saysIn).innerText()).includes(
                    spec.says(folder),
                  ),
                  `${label}: the message does not name the host's log folder`,
                );
                if (spec.line)
                  assert.equal(
                    await page
                      .locator(".header .summary .description")
                      .innerText(),
                    spec.line[profile],
                    `${label}: the page's context line`,
                  );
                if (spec.counts)
                  await contextLineKeepsItsCounts(page, spec.counts);
                await page.mouse.move(0, 0);
                if (body.region)
                  await regionLook(page, {
                    count: body.region.count,
                    forcedColors,
                  });
                const geometry = await geometryAndContrast(page);
                const tree = await accessibility(
                  page,
                  spec.header ? undefined : [],
                );
                const named = await messageLink(
                  page,
                  spec.link,
                  "Open Log Folder",
                );
                // a keyboard user reaches the link and presses Enter on it; the dialog opens
                await page.keyboard.press("Tab");
                await key(page, spec.link).focus();
                await pressWhileFailing(page, failure);
                assert.deepEqual(await openLogFolderCalls(page), [
                  { command: "open_log_folder" },
                ]);
                await logFolderDialog(page, {
                  title: logFolderTitle,
                  body: failure,
                });
                // the focus the dialog's button holds is drawn, and measured
                const focused = await geometryAndContrast(page);
                assert.notEqual(
                  focused.focusContrast,
                  null,
                  `${label}: no focus was measured`,
                );
                await record(page, failures, label, {
                  ...geometry,
                  ...tree,
                  ...named,
                  focusContrast: focused.focusContrast,
                });
                if (
                  width === 480 &&
                  theme === "light" &&
                  forcedColors === "none"
                )
                  await dialogMutationsFail(page, failure);
                await closeLogFolderDialog(page, spec.link);
                // the link has its focus back, drawn, and the page is as it was
                const back = await geometryAndContrast(page);
                assert.notEqual(
                  back.focusContrast,
                  null,
                  `${label}: no focus was measured on the link`,
                );
                await record(page, failures, `${label}-closed`, back);
                if (
                  width === 480 &&
                  theme === "light" &&
                  forcedColors === "none"
                ) {
                  // a page left inert with no dialog over it must fail the geometry check
                  await page.evaluate(() => {
                    document.getElementById("app").inert = true;
                  });
                  await assert.rejects(
                    geometryAndContrast(page),
                    /inert with no dialog/,
                  );
                  await page.evaluate(() => {
                    document.getElementById("app").inert = false;
                  });
                }
                if (
                  width === 480 &&
                  theme === "light" &&
                  forcedColors === "none"
                ) {
                  // a link that lost its role, or its text's name, must fail the check
                  await key(page, spec.link).evaluate((element) =>
                    element.removeAttribute("role"),
                  );
                  await assert.rejects(
                    messageLink(page, spec.link, "Open Log Folder"),
                    /not a link in the tree/,
                  );
                  await key(page, spec.link).evaluate((element) => {
                    element.setAttribute("role", "link");
                    element.setAttribute("aria-label", "Open it");
                  });
                  await assert.rejects(
                    messageLink(page, spec.link, "Open Log Folder"),
                    /accessible name/,
                  );
                }
              },
            );
          }
    }

  // a running state with the budget line shown and the editor offered, on each host: the
  // header and the footer together stay within the host's bound at the default size.
  // the page lists the bridge's editor document's pools first, a draft card for each one the
  // snapshot lacks, and then the snapshot's pools the document lacks; this state is for the
  // header, the footer and the scale, not for its pool list
  for (const profile of ["axpc", "axmc"]) {
    const { footer } = views[profile].calm.window;
    assert.equal(footer.github.length, 1);
    assert.deepEqual(Object.keys(footer).sort(), [
      "configuration",
      "github",
      "note",
    ]);
    assert.equal(
      views[profile].calm.window.body.region.items.length,
      calmItems[profile],
      `${profile}: the calm state's items`,
    );
    assert.equal(
      views[profile].calm.window.body.header.line,
      calmLine[profile],
      `${profile}: the calm state's context line`,
    );
    for (const width of [880, 480])
      for (const theme of ["light", "dark"])
        for (const forcedColors of ["none", "active"]) {
          const label = `${profile}-calm-${width}-${theme}-${forcedColors}`;
          await inState(
            label,
            {
              profile,
              width,
              theme,
              forcedColors,
              scenario: "calm",
            },
            async ({ page, failures }) => {
              await page.mouse.move(0, 0);
              // the Windows fixture's listeners that do not listen for a cause have an item each
              const items = calmItems[profile];
              assert.equal(await page.locator(".banner").count(), items);
              assert.equal(
                await page.locator(".region").count(),
                items ? 1 : 0,
              );
              assert.equal(await messagesRegions(page).count(), items ? 1 : 0);
              if (!items)
                assert.ok(
                  await listStartsAtItsPanels(page),
                  `${label}: the list starts at its tabs`,
                );
              const geometry = await geometryAndContrast(page);
              await budgetLineKeepsItsInterval(page);
              // the Mac's golden macOS VM has the date of its macOS base to keep whole
              assert.equal(
                await datesStayWhole(page),
                profile === "axmc" ? 1 : 0,
                `${label}: the dates of the image card`,
              );
              assert.equal(
                await page.locator(".header .summary .description").innerText(),
                calmLine[profile],
                `${label}: the page's context line`,
              );
              await contextLineKeepsItsCounts(page, calmCounts[profile]);
              await footerButtonsPlace(page, width === 480);
              const bands =
                width === 880
                  ? await bandHeights(page, bandBounds[profile])
                  : null;
              await record(page, failures, label, { ...geometry, bands });
            },
          );
        }
  }

  // the menu's confirmation window with the longest Quit question, in its own 440 x 240
  // window, and the main window's dialog in its layer, which hold the same buttons
  const quitQuestions = (profile) =>
    Object.values(views[profile])
      .flatMap((view) => view.menu.items)
      .filter((item) => item.action === "quit")
      .map((item) => item.confirmation);
  for (const profile of ["axpc", "axmc"]) {
    const longest = Math.max(
      ...quitQuestions(profile).map((question) => question.body.length),
    );
    const question = views[profile].lost.menu.items.find(
      (item) => item.action === "quit",
    ).confirmation;
    assert.equal(
      question.body.length,
      longest,
      "the bridge's Quit question is not the longest one",
    );
    for (const [scenario, widths] of [
      ["confirmation", [confirmationSize.width]],
      ["stop-dialog", [880, 480]],
    ])
      for (const width of widths)
        for (const [theme, forcedColors] of [
          ["light", "none"],
          ["dark", "none"],
          ["light", "active"],
        ]) {
          const label = `${profile}-${scenario}-${width}-${theme}-${forcedColors}`;
          await inState(
            label,
            {
              profile,
              width,
              theme,
              forcedColors,
              scenario,
            },
            async ({ page, failures }) => {
              await reach(page, scenario);
              if (scenario === "confirmation") {
                assert.equal(
                  await page.locator(".dialog-text p").innerText(),
                  question.body,
                );
                assert.equal(await page.locator(".dialog-button").count(), 2);
              }
              await page.mouse.move(0, 0);
              const geometry = await geometryAndContrast(page);
              // the dialog holds the focus, which is drawn and measured
              assert.notEqual(
                geometry.focusContrast,
                null,
                `${label}: no focus was measured`,
              );
              await record(page, failures, label, geometry);
            },
          );
        }
  }

  for (const width of [880, 480])
    for (const scenario of ["saved-unreadable", "saved-token-wait"]) {
      const label = `axpc-${scenario}-${width}-dark-none`;
      const { page, context, failures } = await open({
        profile: "axpc",
        width,
        theme: "dark",
        forcedColors: "none",
        scenario: scenario === "saved-unreadable" ? "applied" : "review-tokens",
      });
      try {
        if (scenario === "saved-unreadable") {
          await page.evaluate(() => {
            window.__fixture.failReadAfterWrite = true;
          });
          await enter(page, "applied");
          assert.match(
            await page.locator(".config-notice").innerText(),
            /Saved, but config\.toml could not be read again\. Lost contact\. Read/,
          );
        } else {
          await enter(page, "review-tokens");
          await key(page, "release-token:owner/site").check();
          await page.evaluate(() => {
            window.__fixture.holdRemoval = true;
          });
          await page.mouse.move(0, 0);
          await key(page, "confirm-config").focus();
          await page.keyboard.press("Enter");
          await page.waitForFunction(() => window.__fixture.release);
          assert.equal(await active(page), "confirm-config");
          assert.equal(await key(page, "confirm-config").innerText(), "Done");
          assert.equal(
            await key(page, "confirm-config").getAttribute("aria-disabled"),
            "true",
          );
          await page.keyboard.press("Enter");
          assert.equal(await active(page), "confirm-config");
          await imageCardIsDrawn(page);
          const pending = await geometryAndContrast(page);
          await page.screenshot({
            path: path.join(output, `${label}-pending.png`),
          });
          results.push({ label: `${label}-pending`, ...pending });
          await page.evaluate(() => window.__fixture.release());
          await page.waitForFunction(() =>
            document
              .querySelector(".config-notice")
              ?.textContent.includes("Saved"),
          );
        }
        assert.equal(await active(page), "confirm-config");
        assert.equal(await key(page, "confirm-config").count(), 1);
        await imageCardIsDrawn(page);
        const geometry = await geometryAndContrast(page);
        await page.screenshot({ path: path.join(output, `${label}.png`) });
        results.push({ label, ...geometry });
        await page.keyboard.press("Enter");
        assert.equal(await active(page), "heading");
        assert.equal(await key(page, "confirm-config").count(), 0);
        if (scenario === "saved-token-wait") {
          await key(page, "reload-config").click();
          await key(page, "cancel-config").waitFor({ state: "visible" });
          assert.equal(await key(page, "confirm-config").count(), 1);
          assert.notEqual(
            await key(page, "confirm-config").innerText(),
            "Done",
          );
          await page.mouse.move(0, 0);
          await page.keyboard.press("Escape");
          await page.locator('[data-key^="edit-pool:"]').first().click();
          assert.equal(await key(page, "confirm-config").count(), 0);
        }
        assert.deepEqual(failures, []);
      } finally {
        await context.close();
      }
    }

  for (const width of [880, 480]) {
    for (const action of ["reload-config", "check-config"]) {
      const { page, context, failures } = await open({
        profile: "axpc",
        width,
        theme: "light",
        forcedColors: "none",
        scenario: "edit",
      });
      if (action === "check-config") await enter(page, "edit");
      await key(page, "tab:tokens").click();
      await key(page, action).click();
      await key(page, "cancel-config").waitFor({ state: "visible" });
      assert.equal(await active(page), "cancel-config");
      assert.equal(
        await key(page, "tab:pools").getAttribute("aria-selected"),
        "true",
      );
      await geometryAndContrast(page);
      await page.mouse.move(0, 0);
      await page.keyboard.press("Escape");
      assert.equal(await active(page), action);
      assert.equal(await key(page, "confirm-config").count(), 0);
      assert.equal(
        await page.evaluate(() =>
          window.__fixture.calls.some((call) => call.request?.check === false),
        ),
        false,
      );
      assert.deepEqual(failures, []);
      await context.close();
    }

    const { page, context } = await open({
      profile: "axpc",
      width,
      theme: "light",
      forcedColors: "none",
      scenario: "stopped",
    });
    await enter(page, "stopped");
    assert.match(
      await page.locator(".config-review").innerText(),
      /next Start All/,
    );
    await imageCardIsDrawn(page);
    assert.doesNotMatch(
      await page.locator(".config-review").innerText(),
      /jobs? .*fails/,
    );
    await key(page, "start_all").click();
    assert.equal(await key(page, "confirm-config").count(), 0);
    assert.equal(
      await page.evaluate(() =>
        window.__fixture.calls.some((call) => call.request?.check === false),
      ),
      false,
    );
    await key(page, "check-config").click();
    assert.match(
      await page.locator(".config-review").innerText(),
      /job running on them fails/,
    );
    await imageCardIsDrawn(page);
    await page.mouse.move(0, 0);
    await page.keyboard.press("Escape");
    assert.equal(await active(page), "check-config");
    await context.close();
  }

  // a state that uses each of the scale's named exemptions has to exist, so that none is dead
  for (const rule of Object.keys(results[0].exempted))
    assert.ok(
      results.some((result) => result.exempted?.[rule] > 0),
      `no rendered state uses the ${rule} exemption`,
    );

  for (const [
    mutation,
    expected,
    scenario = "edit",
    width = 480,
    measure = "geometry",
    profile = "axpc",
  ] of [
    [".config-input { width: 1500px !important; }", /overflow/],
    [
      ".config-input { color: #eee !important; background: #eee !important; }",
      /text contrast/,
    ],
    [null, /label|accessible name/],
    // a field one step under the control height still clears the target size
    [".field { min-height: 26px !important; }", /control height/],
    [
      ".row { min-height: 0 !important; padding-block: 0 !important; }",
      /row height/,
    ],
    // the checkbox label's padding is what lifts it to the target size
    [
      ".config-checkbox { padding-block: 0 !important; margin-block: 0 !important; }",
      /target height/,
      "review-tokens",
      880,
    ],
    [
      ".caption { font-size: 11px !important; line-height: 14px !important; }",
      /text 11px\/14px/,
    ],
    [".caption { line-height: 20px !important; }", /is not a scale pair/],
    [
      ".pill { padding: 0 !important; width: 20px !important; }",
      /target width/,
    ],
    // a height that does not grow with a taller line is not a minimum
    [".button { height: 28px !important; }", /not a minimum/],
    // the Tokens tab is hidden until selected, so only its own state measures its rows
    [".token-row { height: 20px !important; }", /row height/, "tokens", 880],
    // a Settings checkbox's label is lifted to the target size by a padding and a
    // margin that overlaps the description, so the label has to stay above it
    [
      ".set-label { position: static !important; }",
      /target covered/,
      "settings",
      880,
    ],
    // a checkbox box beside its label's neighbour needs 4 px clear; the box itself is 16 px
    [
      ".set-row { column-gap: 0 !important; }",
      /px from another target/,
      "settings",
      880,
    ],
    [
      ".check { width: 20px !important; height: 20px !important; }",
      /checkbox 20 x 20/,
      "settings",
      880,
    ],
    // an Open run link without its padding is under the target size; without the
    // opposite margin it makes its row taller
    [
      ".run-link { padding-block: 0 !important; margin-block: 0 !important; }",
      /target height/,
      "github",
      880,
    ],
    [
      ".run-link { margin-block: 0 !important; }",
      /grew its row/,
      "github",
      880,
    ],
    // the full window's link, like Open run, is lifted to the target size by its padding
    [
      ".log-link { padding-block: 0 !important; margin-block: 0 !important; }",
      /target height/,
      "no-agent",
      880,
    ],
    // a button painted over the full window's link takes the clicks its padding answers
    [
      ".full-actions .button { position: relative !important; margin-right: -100px !important; }",
      /target covered/,
      "no-agent",
      880,
    ],
    // a button painted over a banner's link takes its clicks
    [
      ".banner-actions .button { position: relative !important; margin-right: -100px !important; }",
      /target covered/,
      "build-failed",
      880,
    ],
    // the link alone in a banner's row keeps the row's height through the padding's
    // opposite margin
    [
      ".log-link { margin-block: 0 !important; }",
      /grew its row/,
      "restart-limit",
      880,
    ],
    // the opposite margin is also what keeps the checkbox labels' rows as they were
    [
      ".set-label { margin-block: 0 !important; }",
      /grew its row/,
      "settings",
      880,
    ],
    [
      ".config-checkbox { margin-block: 0 !important; }",
      /grew its row/,
      "review-tokens",
      880,
    ],
    // a neighbour painted over the link's or the review label's padding takes its clicks
    [
      ".job-name { position: relative !important; }",
      /target covered/,
      "github",
      880,
    ],
    [
      ".config-actions { position: relative !important; margin-top: -16px !important; }",
      /target covered/,
      "review-tokens",
      880,
    ],
    // the region's look, in the light theme outside forced colours, which is the one these
    // controls run in: the band takes the tint of its tone, an item sits under a 1 px divider,
    // the count and each hidden tone word are the view's, each mark is 16 px, a heading is 13/18
    // medium, and its lines are 12/16 in the low tone
    [
      ".region > .banner { background: var(--component-neutral-rest) !important; }",
      /the error band's tint/,
      "first-launch",
      880,
      "region",
    ],
    // a warning state message takes the neutral tint, and no warning tint is added
    [
      ".region > .banner { background: var(--component-destructive-rest) !important; }",
      /the warning band's tint/,
      "waiting-for-docker",
      880,
      "region",
    ],
    [
      ".region-items > li { border-top-width: 0 !important; }",
      /item with a 0px divider/,
      "first-launch",
      880,
      "region",
    ],
    [
      ".region-head p { display: none !important; }",
      /the count is not 1 error · 1 warning/,
      "first-launch",
      880,
      "region",
    ],
    [
      ".vh { position: static !important; width: auto !important; height: auto !important; clip: auto !important; }",
      /no hidden Error: word/,
      "first-launch",
      880,
      "region",
    ],
    // a hidden word that the page takes out of the accessibility tree is not read
    [
      ".vh { display: none !important; }",
      /tone word Error: not exposed to assistive technology/,
      "first-launch",
      880,
      "region",
    ],
    // an action or a link that the page puts above its lines, in the state message's band
    [
      ".banner-body { flex-direction: column-reverse !important; }",
      /the action or link is not under the lines of: error image_cannot_run_jobs/,
      "first-launch",
      880,
      "region",
    ],
    [
      ".banner > svg, .flag { width: 20px !important; height: 20px !important; }",
      /mark 20 x 20, 16 x 16 required/,
      "first-launch",
      880,
      "region",
    ],
    [
      ".banner-body > p.caption { font-size: var(--font-size-body) !important; line-height: var(--line-height-body) !important; }",
      /a line of error image_cannot_run_jobs is 13px\/18px, 12px\/16px required/,
      "first-launch",
      880,
      "region",
    ],
    [
      ".banner-body > p.caption { color: var(--text-neutral-high) !important; }",
      /a line of error image_cannot_run_jobs is not in the low tone/,
      "first-launch",
      880,
      "region",
    ],
    [
      ".label { font-weight: 400 !important; }",
      /the heading of error image_cannot_run_jobs is 13px\/18px weight 400, 13px\/18px weight 500 required/,
      "first-launch",
      880,
      "region",
    ],
    // a message that holds only its heading is a row, and a row is at least 32 px
    [
      ".banner { padding-block: 0 !important; }",
      /row height 18, 32 required/,
      "region-worst-case",
      880,
    ],
    // the region's heading row is a row too
    [
      ".region-head { padding-block: 0 !important; }",
      /row height 18, 32 required: region-head/,
      "first-launch",
      880,
    ],
    // a diagnostics mark has to fit the 16 px column the text is aligned to
    [
      ".diagnostic .m svg { width: 20px !important; height: 20px !important; }",
      /diagnostic mark 20 px/,
      "diagnostics",
      880,
    ],
    // a corner and a spacing value that the scale does not have
    [
      ".card { border-radius: 5px !important; }",
      /radius border-top-left-radius 5px is not a scale radius/,
    ],
    // pills and tabs are fully round, so a radius that is on the scale but not full fails
    [
      ".pill { border-radius: 6px !important; }",
      /radius border-top-left-radius 6px is not full/,
    ],
    [
      ".tab { border-radius: 6px !important; }",
      /radius border-top-left-radius 6px is not full: tab:/,
    ],
    [
      ".tabs { border-radius: 6px !important; }",
      /radius border-top-left-radius 6px is not full: tabs/,
    ],
    // the Tokens tab's chip is in the running view, and a pool's chip on a changed pool that
    // another pool's editing leaves
    [
      ".chip { border-radius: 6px !important; }",
      /radius border-top-left-radius 6px is not full: chip/,
    ],
    [
      ".config-chip { border-radius: 6px !important; }",
      /radius border-top-left-radius 6px is not full: caption config-chip/,
      "removing",
    ],
    // an elliptical corner has a second radius, which is the scale's too
    [
      ".card { border-radius: 8px / 5px !important; }",
      /radius border-top-left-radius 8px 5px is not a scale radius/,
    ],
    [
      ".footer { padding: 6px 24px !important; }",
      /spacing padding-top 6px is not a scale step/,
    ],
    // the dialog buttons are 32 px, as a minimum, in the window and in its layer
    [
      ".dialog-button { min-height: 28px !important; }",
      /control height 28px min, [\d.]+ laid out, 32 required/,
      "confirmation",
      confirmationSize.width,
    ],
    [
      ".dialog-button { height: 32px !important; }",
      /not a minimum/,
      "stop-dialog",
      880,
    ],
    // a Quit question that needs more room than the window has cuts the dialog off at both ends
    [
      ".dialog-text { min-height: 200px !important; }",
      /dialog does not fit the window/,
      "confirmation",
      confirmationSize.width,
    ],
    // the same two for the dialog that an Open Log Folder failure opens over a banner
    [
      ".dialog-button { min-height: 28px !important; }",
      /control height 28px min, [\d.]+ laid out, 32 required/,
      "restart-limit",
      480,
      "alert",
    ],
    [
      ".dialog-text { min-height: 800px !important; }",
      /dialog does not fit the window/,
      "restart-limit",
      480,
      "alert",
    ],
    // the footer's buttons beside the text at the narrow width, and under it at the wide one
    [
      ".config-actions { flex-wrap: nowrap !important; }",
      /so they are beside it/,
      "calm",
      480,
      "place",
    ],
    [
      ".config-actions { flex-direction: column !important; align-items: stretch !important; }",
      /so they are under it/,
      "calm",
      880,
      "place",
    ],
    // labels that may break at a hyphen: the second of a pair that does not fit the line
    // together breaks there instead of moving to the next line whole
    [
      ".pool-label { display: inline !important; }",
      /a label breaks across lines/,
      "labels-stopped",
      480,
      "labels",
    ],
    // the lead in the tone of the labels after it
    [
      ".card-labels .low { color: inherit !important; }",
      /is not in the low tone/,
      "labels-running",
      480,
      "tone",
    ],
    // a label wider than the line, which only breaks inside because it may, runs past the
    // card's edge without that
    [
      ".pool-label { overflow-wrap: normal !important; }",
      /overflow/,
      "labels-running",
      480,
    ],
    // the image card's rows and leftover lines are rows of at least 32 px, with the Settings
    // groups' 112 px term column
    [
      ".image-row { min-height: 0 !important; padding-block: 0 !important; }",
      /row height 18, 32 required: image-row/,
      "calm",
      880,
    ],
    [
      ".image-line { min-height: 0 !important; padding-block: 0 !important; }",
      /row height 18, 32 required: image-line/,
      "image-card-leftovers",
      880,
    ],
    [
      ".image-row { grid-template-columns: 96px minmax(0, 1fr) !important; }",
      /the image rows' term column is not 112 px/,
      "calm",
      880,
      "card",
    ],
    // a date of the card that may break at its hyphens, on the Mac's macOS base row
    [
      ".image-date { white-space: normal !important; }",
      /the date 2026-09-20 breaks across lines/,
      "calm",
      480,
      "dates",
      "axmc",
    ],
    // the header and the footer together take more than the host's bound
    [
      ".footer { padding-block: 24px !important; }",
      new RegExp(
        `header and footer take [\\d.]+ px .*, at most ${bandBounds.axpc} allowed`,
      ),
      "calm",
      880,
      "bands",
    ],
    [
      ".footer { padding-block: 24px !important; }",
      new RegExp(
        `header and footer take [\\d.]+ px .*, at most ${bandBounds.axmc} allowed`,
      ),
      "calm",
      880,
      "bands",
      "axmc",
    ],
  ]) {
    const { page, context } = await open({
      profile,
      width,
      theme: "light",
      forcedColors: "none",
      scenario,
      mutation,
    });
    await reach(page, scenario);
    if (measure === "place")
      await assert.rejects(footerButtonsPlace(page, width === 480), expected);
    else if (measure === "labels")
      await assert.rejects(labelsStayWhole(page), expected);
    else if (measure === "tone")
      await assert.rejects(labelsLeadIsLow(page), expected);
    else if (measure === "region")
      await assert.rejects(
        regionLook(page, {
          count: views[profile][scenario].window.body.region.count,
          forcedColors: "none",
        }),
        expected,
      );
    else if (measure === "bands")
      await assert.rejects(bandHeights(page, bandBounds[profile]), expected);
    else if (measure === "card")
      await assert.rejects(imageCardIsDrawn(page), expected);
    else if (measure === "dates")
      await assert.rejects(datesStayWhole(page), expected);
    else if (measure === "alert") {
      await key(page, logFolderStates[scenario].link).focus();
      await pressWhileFailing(page, logFolderMissing("%LOCALAPPDATA%"));
      await assert.rejects(geometryAndContrast(page), expected);
    } else if (mutation)
      await assert.rejects(geometryAndContrast(page), expected);
    else {
      await key(page, "config-field:0:name").evaluate((element) =>
        element.setAttribute("aria-label", "broken name"),
      );
      await assert.rejects(accessibility(page), expected);
    }
    await context.close();
  }

  // a footer without the editor's part, either of its two lines or the budget line, or with an
  // image line, is not the page the bound is about
  for (const profile of ["axpc", "axmc"]) {
    for (const [selector, part] of [
      [".config-footer", ".footer .config-footer"],
      [".config-texts > p:last-child", ".footer .config-texts > p"],
      [".github-line", ".footer .github-line"],
    ]) {
      const { page, context } = await open({
        profile,
        width: 880,
        theme: "light",
        forcedColors: "none",
        scenario: "calm",
      });
      await bandHeights(page, bandBounds[profile]);
      await page
        .locator(selector)
        .first()
        .evaluate((element) => element.remove());
      await assert.rejects(
        bandHeights(page, bandBounds[profile]),
        new RegExp(
          `the footer has \\d+ of ${part.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}, \\d+ expected`,
        ),
      );
      await context.close();
    }
    const { page, context } = await open({
      profile,
      width: 880,
      theme: "light",
      forcedColors: "none",
      scenario: "calm",
    });
    await page.locator(".footer").evaluate((element) => {
      const line = document.createElement("p");
      line.className = "caption low";
      line.textContent = "Runner image: contract 3";
      element.prepend(line);
    });
    await assert.rejects(
      bandHeights(page, bandBounds[profile]),
      /the footer has 1 of \.footer > \.caption\.low:not\(\.wrap\), 0 expected/,
    );
    await context.close();
  }

  // an image card that is not the view's, or not the card the page is meant to draw, fails: the
  // heading's key, its tabindex, a button in the card, a row's value, a leftover line, a card
  // that is not the last one, and a page whose fixture has no view to compare it with. The
  // editor's review card after it is the one card allowed to follow it
  for (const [scenario, profile, change, expected] of [
    [
      "calm",
      "axpc",
      () =>
        document.querySelector(".image-card h2").removeAttribute("data-key"),
      /the image card's heading key/,
    ],
    [
      "calm",
      "axmc",
      () =>
        document.querySelector(".image-card h2").removeAttribute("tabindex"),
      /the heading takes focus/,
    ],
    [
      "calm",
      "axpc",
      () => {
        const button = document.createElement("button");
        button.textContent = "Build Image";
        document.querySelector(".image-card").append(button);
      },
      /the image card has a button or a link/,
    ],
    [
      "calm",
      "axmc",
      () => {
        document.querySelector(".image-card .image-row dd").textContent +=
          " changed";
      },
      /the image card's images/,
    ],
    [
      "image-card-leftovers",
      "axpc",
      () => document.querySelector(".image-card .image-line").remove(),
      /the image card's leftovers/,
    ],
    [
      "calm",
      "axpc",
      () => {
        const card = document.createElement("section");
        card.className = "card";
        document.querySelector("#panel-pools").append(card);
      },
      /the image card is not the last card of Pools/,
    ],
    [
      "calm",
      "axpc",
      () => {
        const review = document.createElement("section");
        review.className = "card config-review";
        document
          .querySelector("#panel-pools")
          .insertBefore(review, document.querySelector(".image-card"));
      },
      /the image card is not the last card of Pools/,
    ],
    [
      "calm",
      "axmc",
      () => {
        window.__fixture.view = undefined;
      },
      /gives no image card to compare it with/,
    ],
  ]) {
    const { page, context } = await open({
      profile,
      width: 880,
      theme: "light",
      forcedColors: "none",
      scenario,
    });
    await imageCardIsDrawn(page);
    await page.evaluate(change);
    await assert.rejects(imageCardIsDrawn(page), expected);
    await context.close();
  }
  // the editor's review card, which follows the image card while it shows, is not a fault
  {
    const { page, context } = await open({
      profile: "axpc",
      width: 880,
      theme: "light",
      forcedColors: "none",
      scenario: "calm",
    });
    await page.evaluate(() => {
      const review = document.createElement("section");
      review.className = "card config-review";
      document.querySelector("#panel-pools").append(review);
    });
    await imageCardIsDrawn(page);
    await context.close();
  }

  // a budget line whose "15 s" has a plain space breaks between them where it wraps there
  {
    const { page, context } = await open({
      profile: "axpc",
      width: 880,
      theme: "light",
      forcedColors: "none",
      scenario: "calm",
    });
    await budgetLineKeepsItsInterval(page);
    await page.locator(".github-line").evaluate((element) => {
      element.firstChild.data = element.firstChild.data.replace("\u00a0", " ");
    });
    await assert.rejects(
      budgetLineKeepsItsInterval(page),
      /breaks between 15 and s/,
    );
    await context.close();
  }
  // a context line whose counts have plain spaces breaks between a count and its word
  // where it wraps there
  for (const profile of ["axpc", "axmc"]) {
    const { page, context } = await open({
      profile,
      width: 880,
      theme: "light",
      forcedColors: "none",
      scenario: "calm",
    });
    await contextLineKeepsItsCounts(page, calmCounts[profile]);
    await page.locator(".header .summary .description").evaluate((element) => {
      element.firstChild.data = element.firstChild.data.replaceAll(
        "\u00a0",
        " ",
      );
    });
    await assert.rejects(
      contextLineKeepsItsCounts(page, calmCounts[profile]),
      /breaks between the count/,
    );
    await context.close();
  }
  console.log(
    `Chromium ${browser.version()}: ${results.length} rendered states passed; overflow, contrast, label, removed-pool heading, control height, minimum height, row height, token row height, target height and width, text pair, target hit area on labels and the Open run and Open Log Folder links, checkbox size and clearance, labels and Open run link keeping their rows, diagnostics mark size, text size, scale radius, scale spacing, dialog button height, dialog fit, Open Log Folder dialog role, description, inert page and sole button, header and footer height, missing footer part, an image line added to the footer, image row height, image line height, image term column, image date break, image card heading key, heading tabindex, button in the card, changed row value, missing leftover line, card not last, review card before it, missing view, footer button place, budget line break, context line break, label break, label tone, messages region band, divider, count, hidden tone word, hidden word in the accessibility tree, mark size, action placement, line size and tone, heading weight, message row and heading row, over-wide label, path break and Reload config.toml button name and look mutation controls failed as required.`,
  );
} finally {
  await writeFile(
    path.join(output, "results.json"),
    `${JSON.stringify({ browser: browser.version(), results }, null, 2)}\n`,
  );
  await browser.close();
}

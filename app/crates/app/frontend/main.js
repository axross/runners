// the main window: it draws the view the app sends, and calls back only through the
// app's commands. It never navigates away, opens a window or keeps a token.

import { askConfirmation, cancelDialog, dialogOpen } from "./dialog.js";
import { keyOf } from "./controls.js";
import { ConfigEditor } from "./config-editor.js";
import { say } from "./live.js";
import { renderWindow } from "./render.js";
import { newestFirst } from "./revision.js";
import { clearTypedTokens, tokenKey, tokenRows } from "./tokens.js";
import { closeTip, resetTips } from "./tooltip.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const app = document.getElementById("app");

const state = {
  view: null,
  /** the view as text, so that a view that has not changed is not drawn again. */
  drawn: "",
  /** the tab on show; chosen from the first list the window draws. */
  tab: null,
  /** what the last action that failed said, until the next action. */
  notice: null,
};

const RETRY_MS = 500;
let composing = false;
let readEditor = false;
const editor = new ConfigEditor(
  invoke,
  (focus = null) => {
    if (state.view) draw(state.view, focus);
  },
  say,
);

/** whether a view is the newest the window has had, whichever route it came by. */
const isCurrent = newestFirst();

// ---- reading the view

function listOf(view) {
  return view?.window.body.kind === "list" ? view.window.body : null;
}

function rowOf(view, repository) {
  const tokens = listOf(view)?.tokens;
  return (
    tokens && tokenRows(tokens).find((row) => tokenKey(row) === repository)
  );
}

/** which token forms the view shows open: the page's state is the view's. */
function openForms(view) {
  const tokens = listOf(view)?.tokens;
  const rows = tokens ? tokenRows(tokens) : [];
  const editing = rows.find((row) => row.form);
  const removing = rows.find((row) => row.confirming_removal);
  return {
    editing: editing ? tokenKey(editing) : null,
    removing: removing ? tokenKey(removing) : null,
  };
}

// ---- focus

function elementOfKey(key) {
  return [...app.querySelectorAll("[data-key]")].find(
    (element) => element.dataset.key === key,
  );
}

/** the key of the focused element, when focus is in the window's content. */
function focusedKey() {
  const element = document.activeElement;
  return element && app.contains(element)
    ? (element.dataset.key ?? null)
    : null;
}

function focusKey(key) {
  const element = elementOfKey(key);
  element?.focus();
  return element !== undefined;
}

function focusHeading() {
  focusKey("heading");
}

/**
 * where focus goes when the element that had it is gone: an Open run that went away
 * with its runner hands focus to its pool's heading, anything else to the window's.
 */
function focusInstead(key) {
  if (key.startsWith("run:")) {
    const pool = key.slice("run:".length, key.lastIndexOf(":"));
    if (focusKey(`pool:${pool}`)) {
      return;
    }
    const draft = editor.pools.find(
      (row) =>
        !row.removed &&
        row.source !== null &&
        editor.document?.pools[row.source].name === pool,
    );
    if (draft && focusKey(`edit-heading:${draft.id}`)) return;
  }
  focusHeading();
}

// ---- drawing

/** keeps a draft field's caret across snapshots, deferring redraws during IME input. */
function draw(view, focusRequest = null) {
  editor.update(view.window.editor);
  if (composing) {
    state.view = view;
    return;
  }
  const active = document.activeElement;
  const selection =
    active?.dataset?.key?.startsWith("config-field:") &&
    typeof active.selectionStart === "number"
      ? [active.selectionStart, active.selectionEnd, active.selectionDirection]
      : null;
  const before = focusRequest ?? focusedKey();
  const scroller = elementOfKey("scroller");
  const scrolled = scroller ? scroller.scrollTop : 0;

  const list = listOf(view);
  if (list && state.tab === null) {
    const forms = openForms(view);
    state.tab =
      forms.editing || forms.removing ? "tokens" : list.header.opens_on;
  }
  if (list && focusRequest === "cancel-config") {
    state.tab = "pools";
  }
  state.view = view;
  state.drawn = JSON.stringify(view);

  resetTips();
  app.replaceChildren(...renderWindow(view, context));
  const next = elementOfKey("scroller");
  if (next) {
    next.scrollTop = scrolled;
  }
  if (before !== null && !focusKey(before)) {
    focusInstead(before);
  }
  if (selection && focusRequest === null)
    document.activeElement?.setSelectionRange?.(...selection);
  if (
    focusRequest?.startsWith("edit-heading:") ||
    focusRequest === "cancel-config"
  )
    elementOfKey(focusRequest)?.scrollIntoView?.({ block: "nearest" });
}

/**
 * draws the view `shown` carries when it differs from the one drawn, and says what the
 * app announces. A view older than the one drawn is not drawn, but what it announces is
 * still said: no other view carries it.
 */
function apply(shown, { focus = null } = {}) {
  const { view, announce } = shown;
  if (
    isCurrent(shown.revision) &&
    (focus !== null || JSON.stringify(view) !== state.drawn)
  ) {
    draw(view, focus);
  }
  say(announce);
  if (!readEditor && editor.access && !editor.access.read_reason) {
    readEditor = true;
    editor.read();
  }
}

function redraw() {
  if (state.view) {
    draw(state.view);
  }
}

// ---- calling the app

/**
 * says a failure in the live region and, in a window that has a header, shows it in the
 * header's notice line. The full window draws no notice, so it keeps none: a list that
 * replaces it would show the sentence with no context. The window is drawn again only when
 * the notice it keeps changes, so that focus is not moved after the live region speaks.
 */
function fail(error) {
  const sentence = String(error);
  const notice = state.view?.window.body.kind === "full" ? null : sentence;
  say([sentence]);
  if (notice !== state.notice) {
    state.notice = notice;
    redraw();
  }
}

async function run(command, args = {}) {
  if (state.notice !== null) {
    state.notice = null;
    redraw();
  }
  try {
    await invoke(command, args);
  } catch (error) {
    fail(error);
  }
}

/** the view the app holds, as `apply` takes it. */
function readView(forms) {
  return invoke("read_view", forms ? { forms } : {});
}

async function showForms(next, focus) {
  try {
    apply(await readView(next), { focus });
  } catch (error) {
    fail(error);
  }
}

// ---- tokens

function openForm(repository) {
  selectTab("tokens");
  showForms({ editing: repository, removing: null }, `field:${repository}`);
}

function openRemoval(repository) {
  selectTab("tokens");
  showForms(
    { editing: null, removing: repository },
    `cancel-remove:${repository}`,
  );
}

function cancelForm(repository) {
  const { removing } = openForms(state.view);
  showForms({ editing: null, removing }, `row:${repository}:primary`);
}

function cancelRemoval(repository) {
  const { editing } = openForms(state.view);
  showForms({ editing, removing: null }, `row:${repository}:remove`);
}

async function removeToken(repository, organization) {
  if (organization) {
    await run("remove_organization_token", { organization: repository });
  } else {
    await run("remove_token", { repository });
  }
  try {
    apply(await readView(), { focus: `row:${repository}:primary` });
  } catch (error) {
    fail(error);
  }
}

/**
 * passes the field's token to the app and clears the field at once, whatever comes of
 * it. The page holds the token nowhere else, and shows no token back.
 */
async function saveToken(repository, field, organization) {
  if (state.notice !== null) {
    state.notice = null;
  }
  const sent = organization
    ? invoke("set_organization_token", {
        organization: repository,
        token: field.value,
      })
    : invoke("set_token", { repository, token: field.value });
  field.value = "";
  field.dispatchEvent(new Event("input"));
  try {
    await sent;
    const shown = await readView();
    const failed = rowOf(shown.view, repository)?.form;
    apply(shown, {
      focus: failed ? `field:${repository}` : `row:${repository}:primary`,
    });
  } catch (error) {
    fail(error);
  }
}

// ---- controls

/** asks `control`'s question in the window, then runs `command`. */
function ask(question, { command, iconName, returnTo }) {
  if (!question) {
    run(command);
    return;
  }
  askConfirmation(question, {
    iconName,
    confirmed: () => run(command),
    returnFocus: () => returnTo !== null && focusKey(returnTo),
  });
}

/** runs `control`'s action; `button` is the element pressed, whose key focus returns to. */
function press(control, button) {
  const action = control.action;
  const key = button?.dataset.key ?? keyOf(action);
  if (typeof action !== "string") {
    const [[name, repository]] = Object.entries(action);
    if (name === "remove_token") {
      openRemoval(repository);
    } else {
      openForm(repository);
    }
    return;
  }
  switch (action) {
    case "start_all":
    case "try_again":
      run(action);
      break;
    case "build_image":
      run("build");
      break;
    case "stop_all":
    case "stop_build":
      ask(control.confirmation, {
        command: action,
        iconName: "square",
        returnTo: key,
      });
      break;
    default:
      break;
  }
}

function selectTab(name) {
  state.tab = name;
  for (const tab of app.querySelectorAll("[role=tab]")) {
    const selected = tab.dataset.tab === name;
    tab.setAttribute("aria-selected", String(selected));
    tab.setAttribute("tabindex", selected ? "0" : "-1");
  }
  for (const panel of app.querySelectorAll("[role=tabpanel]")) {
    panel.hidden = panel.id !== `panel-${name}`;
  }
}

/** opens the job a pool's runner runs; the app builds the address and opens it. */
function openRun(pool, runner) {
  run("open_job", { pool, runner });
}

const COMMAND_OF_LINK = { log_folder: "open_log_folder" };

function openLink(opens) {
  run(COMMAND_OF_LINK[opens]);
}

/** a card's pill selects the Tokens tab with focus on the repository's row. */
function gotoToken(repository) {
  selectTab("tokens");
  focusKey(`row:${repository}:primary`);
}

/**
 * turns a setting on or off. Focus stays on its checkbox, the agent writes the change,
 * and the next view shows and announces what it came to. the editor waits for the call,
 * which returns once the change is saved, refused, unanswered or cut off.
 */
function setSetting(key, on) {
  editor.whileSettingSaves({ key, on }, () => run("set_setting", { key, on }));
}

function openLoginItems() {
  run("open_login_items");
}

const context = {
  editor,
  get tab() {
    return state.tab;
  },
  get notice() {
    return state.notice;
  },
  press,
  selectTab,
  gotoToken,
  openRun,
  openLink,
  saveToken,
  cancelForm,
  cancelRemoval,
  removeToken,
  setSetting,
  openLoginItems,
};

// ---- keys

/** the token form or question around the focused element, with its repository. */
function openAround(element) {
  const form = element?.closest?.(".token-form, .token-confirm");
  const repository = form
    ?.closest("[data-token-key]")
    ?.getAttribute("data-token-key");
  return form && repository
    ? { repository, removal: form.classList.contains("token-confirm") }
    : null;
}

function escape(event) {
  event.preventDefault();
  if (closeTip()) {
    return;
  }
  if (dialogOpen()) {
    cancelDialog();
    return;
  }
  const around = openAround(document.activeElement);
  if (around) {
    (around.removal ? cancelRemoval : cancelForm)(around.repository);
    return;
  }
  if (editor.cancel({ panelShown: state.tab === "pools" })) return;
  invoke("hide_window");
}

/** arrow keys, Home and End move between the tabs, which then show their panel. */
function moveBetweenTabs(event) {
  const tabs = [...app.querySelectorAll("[role=tab]")];
  const at = tabs.indexOf(event.target);
  const target = {
    ArrowRight: tabs[(at + 1) % tabs.length],
    ArrowLeft: tabs[(at - 1 + tabs.length) % tabs.length],
    Home: tabs[0],
    End: tabs[tabs.length - 1],
  }[event.key];
  if (at >= 0 && target) {
    event.preventDefault();
    selectTab(target.dataset.tab);
    target.focus();
  }
}

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    escape(event);
  } else {
    moveBetweenTabs(event);
  }
});
document.addEventListener("compositionstart", () => {
  composing = true;
});
document.addEventListener("compositionend", () => {
  composing = false;
  redraw();
});

// the app says so before it hides the window, from every place it does, so a token half
// typed is cleared whether or not the web view reports the window hidden; the change of
// visibility is a second route to the same.
listen("marshal:hidden", () => clearTypedTokens());

document.addEventListener("visibilitychange", () => {
  if (document.hidden) {
    clearTypedTokens();
  } else if (!dialogOpen()) {
    focusHeading();
  }
});

// ---- starting

listen("marshal:view", (event) => apply(event.payload));

listen("marshal:confirm", (event) => {
  const { action, question } = event.payload;
  const opener = focusedKey();
  ask(question, { command: action, iconName: "square", returnTo: opener });
});

async function load() {
  for (;;) {
    try {
      apply(await readView());
      focusHeading();
      return;
    } catch {
      // the app has no view to give yet: ask again in a moment
      await new Promise((resolve) => setTimeout(resolve, RETRY_MS));
    }
  }
}

load();

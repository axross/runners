// the messages region, the pool cards with their runners and diagnostics, the image card and the
// footer: the text of every field is set as text.

import {
  controlButton,
  destinationKey,
  keyOf,
  nextId,
  textLink,
} from "./controls.js";
import { h } from "./dom.js";
import { editorPools, RELOAD_FROM_ITEM } from "./editor.js";
import { icon } from "./icons.js";

/** the mark a runner's or a pool's state carries; the state is always written out too. */
function mark(name) {
  switch (name) {
    case "check":
      return icon("check", 20, "mark check");
    case "ring":
      return h(
        "span",
        { class: "mark", "aria-hidden": "true" },
        h("span", { class: "ring" }),
      );
    case "history":
      return icon("history", 20, "mark history");
    case "stop":
      return icon("square", 20, "mark stop");
    case "flag":
      return h(
        "span",
        { class: "flag", "aria-hidden": "true" },
        icon("alert", 20),
      );
    default:
      return icon("dash", 20, "mark unknown");
  }
}

function bannerMark(banner) {
  if (banner.tone === "error") {
    return mark("flag");
  }
  if (banner.tone === "warning") {
    return icon("warning", 20);
  }
  switch (banner.kind) {
    case "lost_contact":
      return icon("slashed", 20);
    case "building":
    case "stopping_build":
    case "starting":
    case "stopping":
    case "quitting":
      return mark("ring");
    default:
      return icon("info", 20);
  }
}

/**
 * what tells a banner's link from every other link in a key: its kind and destination, and
 * the message's own `key` where the view gives one, since a kind that has several messages,
 * as a listener's has one for each pool, can name one destination in all of them.
 */
function bannerLinkKey(banner, link) {
  const own = banner.key ? `${banner.key}:` : "";
  return `banner-link:${banner.kind}:${own}${destinationKey(link.opens)}`;
}

function bannerBody(banner, ctx, { state }) {
  const lines = banner.lines;
  const boxed = state && banner.tone === "error" && lines.length > 1;
  const details = boxed ? lines.slice(0, -1) : [];
  const plain = boxed ? lines.slice(-1) : lines;
  return h(
    "div",
    { class: "banner-body" },
    h(
      "p",
      { class: "label" },
      h("span", { class: "vh", text: banner.tone_word }),
      banner.heading,
    ),
    details.length > 0
      ? h(
          "ul",
          { class: "details" },
          details.map((line) =>
            h(
              "li",
              { class: "description" },
              h("span", { class: "wrap", text: line }),
            ),
          ),
        )
      : null,
    plain.map((line) => h("p", { class: "caption low wrap", text: line })),
    messageActions(banner, ctx, {
      className: "banner-actions",
      actionKey: (action) => `banner:${keyOf(action)}`,
      linkKey: (link) => bannerLinkKey(banner, link),
    }),
  );
}

/**
 * a message's button as the page offers it. The configuration item's Reload config.toml runs
 * the editor's reload, so it is held back for the reasons the footer's button is held back
 * for, and has its own name; every other button is the view's control as it came.
 */
function offered(action, ctx) {
  if (action.action !== "reload_configuration") {
    return { control: action, name: undefined };
  }
  const reason = ctx.editor?.reloadReason ?? null;
  return {
    control: reason
      ? { ...action, look: "neutral", available: false, reason }
      : action,
    name: RELOAD_FROM_ITEM,
  };
}

export function messageActions(
  message,
  ctx,
  { className, actionKey, linkKey },
) {
  const { link } = message;
  const action = message.action ? offered(message.action, ctx) : null;
  return action || link
    ? h(
        "div",
        { class: className },
        action
          ? controlButton(action.control, {
              shape: "button",
              key: actionKey(action.control.action),
              name: action.name,
              onPress: (button) => ctx.press(action.control, button),
            })
          : null,
        link
          ? textLink({
              className: "log-link caption",
              key: linkKey(link),
              text: link.label,
              onActivate: (pressed) => ctx.openLink(link.opens, pressed),
            })
          : null,
      )
    : null;
}

function messageBox(banner, ctx, { state = false } = {}) {
  return h(
    "section",
    { class: "banner", "data-kind": banner.kind, "data-tone": banner.tone },
    bannerMark(banner),
    bannerBody(banner, ctx, { state }),
  );
}

/**
 * the region that leads the scrolling list, over every tab, as one card: its heading and
 * the count beside it, the state message, then the items in a list. It is not drawn while
 * it holds nothing, so it takes no height. The count is outside the heading that names the
 * region.
 */
export function region(leading, ctx) {
  if (!leading.state && leading.items.length === 0) {
    return null;
  }
  const headingId = nextId("messages");
  return h(
    "section",
    { class: "region", "aria-labelledby": headingId },
    h(
      "div",
      { class: "region-head" },
      h("h2", {
        id: headingId,
        class: "label description",
        text: leading.heading,
      }),
      leading.count
        ? h("p", { class: "caption low", text: leading.count })
        : null,
    ),
    leading.state ? messageBox(leading.state, ctx, { state: true }) : null,
    leading.items.length > 0
      ? h(
          "ul",
          { class: "region-items" },
          leading.items.map((item) => h("li", {}, messageBox(item, ctx))),
        )
      : null,
  );
}

/**
 * a runner's GitHub column: GitHub's state in words, and for a busy runner whose job is
 * known, the job's name and its Open run link. The link carries no address: the app
 * builds the job's page from the pool's repository and opens it.
 */
function githubCell(card, row, ctx) {
  if (!row.github) {
    return null;
  }
  const open = row.open_run;
  return h(
    "div",
    { class: "g" },
    h(
      "span",
      { class: "caption github-state" },
      row.github,
      row.github_checked
        ? h("span", { class: "low", text: ` · ${row.github_checked}` })
        : null,
    ),
    row.job
      ? h(
          "span",
          { class: "caption job wrap" },
          h("span", { class: "job-name", text: row.job }),
          open
            ? textLink({
                className: "run-link",
                key: `run:${card.name}:${open.runner}`,
                text: open.label,
                name: open.name,
                onActivate: () => ctx.openRun(card.name, open.runner),
              })
            : null,
        )
      : null,
  );
}

function runnerRow(card, row, ctx) {
  return h(
    "li",
    { class: "row" },
    h(
      "span",
      { class: "m", "aria-hidden": "true" },
      row.mark ? mark(row.mark) : null,
    ),
    h(
      "span",
      { class: "n" },
      h("span", { class: "vh", text: `${card.name}, ` }),
      row.name,
    ),
    h("span", { class: "s", text: row.state }),
    row.container
      ? h("span", { class: "c caption low wrap", text: row.container })
      : null,
    githubCell(card, row, ctx),
    row.since ? h("span", { class: "t caption low", text: row.since }) : null,
    row.detail
      ? h("span", { class: "d caption low wrap", text: row.detail })
      : null,
  );
}

function diagnosticItem(item) {
  const where = item.from
    ? `${item.container} · from ${item.from}`
    : item.container;
  return h(
    "li",
    { class: "diagnostic" },
    h(
      "span",
      { class: "m", "aria-hidden": "true" },
      item.problem ? icon("warning", 16) : h("span", { class: "dot" }),
    ),
    h("span", { class: "x caption wrap", text: item.text }),
    h("span", { class: "c caption low wrap", text: where }),
  );
}

function diagnostics(section) {
  return h(
    "div",
    { class: "diagnostics" },
    h(
      "div",
      { class: "diagnostics-head" },
      h("h3", { text: section.heading }),
      h("span", { class: "caption low wrap", text: section.summary }),
    ),
    section.notes.map((note) =>
      h("p", { class: "notes caption low wrap", text: note }),
    ),
    section.items.length > 0
      ? h(
          "ul",
          { class: "diagnostic-items" },
          section.items.map(diagnosticItem),
        )
      : null,
  );
}

/**
 * an always-on card's labels line: the view's words, drawn with the lead in the low tone
 * and each label, comma attached, kept whole. A card with none (an on-demand pool, or a
 * page that was handed no field) draws no line.
 */
function labelsLine(labels) {
  if (!labels) {
    return null;
  }
  const items = labels.items.flatMap((item, at) => [
    at === 0 ? null : " ",
    h("span", { class: "pool-label", text: item }),
  ]);
  return h(
    "p",
    { class: "caption card-line card-labels" },
    h("span", { class: "low", text: labels.lead }),
    items,
  );
}

function card(poolCard, ctx) {
  const headingId = nextId("pool");
  const tokenKey = poolCard.organization ?? poolCard.repository;
  const note = poolCard.note
    ? h(
        "div",
        { class: "card-note" },
        h("p", { class: "description wrap", text: poolCard.note }),
        poolCard.pill
          ? controlButton(poolCard.pill, {
              shape: "pill",
              key: `pill:${keyOf(poolCard.pill.action)}`,
              name: `${poolCard.pill.label} for ${poolCard.organization ? "organisation " : ""}${tokenKey}`,
              onPress: () => ctx.gotoToken(tokenKey, poolCard.pill.action),
            })
          : null,
      )
    : null;
  return h(
    "section",
    { class: "card", "aria-labelledby": headingId },
    h(
      "div",
      { class: "card-head" },
      h("h2", {
        id: headingId,
        class: "row-label wrap",
        // focus lands here only when a focused Open run goes away with its runner
        tabindex: "-1",
        "data-key": `pool:${poolCard.name}`,
        text: poolCard.name,
      }),
      h("span", {
        class: "caption low wrap",
        text: poolCard.organization ? `organisation ${tokenKey}` : tokenKey,
      }),
      h("span", { class: "grow" }),
      h(
        "span",
        { class: "caption card-state" },
        poolCard.mark ? mark(poolCard.mark) : null,
        poolCard.line,
      ),
    ),
    poolCard.on_demand
      ? h(
          "div",
          { class: "card-note" },
          h("p", { class: "description wrap", text: poolCard.on_demand.line }),
          poolCard.on_demand.detail
            ? h("p", {
                class: "caption low wrap",
                text: poolCard.on_demand.detail,
              })
            : null,
        )
      : poolCard.organization && poolCard.runner_group
        ? h("p", {
            class: "caption low wrap card-line",
            text: `Runs jobs for the repositories that the runner group ${poolCard.runner_group} admits`,
          })
        : null,
    labelsLine(poolCard.labels),
    note,
    poolCard.github_notes.map((githubNote) =>
      h(
        "div",
        { class: "card-note github-note" },
        h("p", { class: "description wrap", text: githubNote.text }),
        githubNote.line
          ? h("p", { class: "caption low wrap", text: githubNote.line })
          : null,
      ),
    ),
    poolCard.runners.length > 0
      ? h(
          "ul",
          { class: "runners" },
          poolCard.runners.map((row) => runnerRow(poolCard, row, ctx)),
        )
      : null,
    poolCard.diagnostics ? diagnostics(poolCard.diagnostics) : null,
  );
}

/** the Pools panel: a card per pool, or what stands where they would be. */
export function poolsPanel(list, ctx) {
  if (ctx.editor?.access) return editorPools(ctx.editor, list, ctx, card);
  const content =
    list.pools.length > 0
      ? h(
          "div",
          {
            class: `pools${list.stale ? " stale" : ""}`,
            role: "region",
            "aria-label": "Pools",
            tabindex: "0",
            "data-key": "pools",
          },
          list.pools.map((poolCard) => card(poolCard, ctx)),
        )
      : null;
  return [
    content,
    list.pools_note
      ? h("p", { class: "description low pools-note", text: list.pools_note })
      : null,
  ];
}

/** what the image card's mark is for a tone: a neutral state word has none. */
function imageMark(tone) {
  switch (tone) {
    case "busy":
      return mark("ring");
    case "warning":
      return icon("warning", 20, "mark");
    case "error":
      return mark("flag");
    default:
      return null;
  }
}

/** a value as text, with each date kept in one piece so that it never breaks at a hyphen. */
function withDates(text) {
  return text
    .split(/(\d{4}-\d{2}-\d{2})/)
    .map((part, at) =>
      at % 2 === 1 ? h("span", { class: "image-date", text: part }) : part,
    );
}

function imageRow(row) {
  return h(
    "div",
    { class: "image-row" },
    h("dt", { class: "set-term", text: row.term }),
    h("dd", { class: "image-value wrap" }, withDates(row.value)),
  );
}

/** an image's block: its label and its state word with the tone's mark, then its rows. */
function imageBlock(block) {
  const labelId = nextId("image");
  return h(
    "div",
    { class: "image-block", role: "group", "aria-labelledby": labelId },
    h(
      "div",
      { class: "card-head" },
      h("h3", { id: labelId, class: "row-label wrap", text: block.label }),
      h("span", { class: "grow" }),
      h(
        "span",
        { class: "caption card-state" },
        imageMark(block.tone),
        block.word,
      ),
    ),
    block.rows.length > 0
      ? h("dl", { class: "image-rows" }, block.rows.map(imageRow))
      : null,
  );
}

function imageLeftovers(leftovers) {
  const headingId = nextId("image-leftovers");
  return h(
    "div",
    { class: "image-leftovers", role: "group", "aria-labelledby": headingId },
    h(
      "div",
      { class: "card-head" },
      h("h3", {
        id: headingId,
        class: "row-label wrap",
        text: leftovers.heading,
      }),
    ),
    h(
      "ul",
      { class: "leftover-lines" },
      leftovers.lines.map((line) =>
        h("li", { class: "image-line description wrap", text: line }),
      ),
    ),
  );
}

/**
 * the image card, the last card of the Pools tab: a block for each image, then what a stop
 * left behind. Its heading has the key the view gives it, which the image items' jump moves
 * focus to; it shows no warning and no button.
 */
export function imageCard(card) {
  const headingId = nextId("image-card");
  return h(
    "section",
    { class: "card image-card", "aria-labelledby": headingId },
    h(
      "div",
      { class: "card-head" },
      h("h2", {
        id: headingId,
        class: "row-label wrap",
        // focus lands here only by a jump
        tabindex: "-1",
        "data-key": card.key,
        text: card.title,
      }),
    ),
    card.note
      ? h("p", { class: "description low wrap image-note", text: card.note })
      : null,
    card.images.map(imageBlock),
    card.leftovers ? imageLeftovers(card.leftovers) : null,
  );
}

/** the footer: GitHub's request budget, the configuration path, and the note. */
export function footer(model, configuration = null, expanded = false) {
  return h(
    "footer",
    { class: expanded ? "footer config-expanded" : "footer" },
    model.github.map((line) =>
      h("p", { class: "caption low wrap github-line", text: line }),
    ),
    configuration ??
      h("p", {
        class: "caption low wrap",
        text: model.configuration,
      }),
    h("p", {
      class: "caption low wrap",
      text: model.note,
    }),
  );
}

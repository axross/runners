// the banners, the pool cards with their runners and diagnostics, and the footer: the
// text of every field is set as text.

import { controlButton, keyOf, nextId, textLink } from "./controls.js";
import { h } from "./dom.js";
import { editorPools } from "./editor.js";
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

function bannerBody(banner, ctx) {
  const lines = banner.lines;
  const boxed = banner.tone === "error" && lines.length > 1;
  const details = boxed ? lines.slice(0, -1) : [];
  const plain = boxed ? lines.slice(-1) : lines;
  return h(
    "div",
    { class: "banner-body" },
    h("p", { class: "label", text: banner.heading }),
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
    plain.map((line) => h("p", { class: "description low wrap", text: line })),
    messageActions(banner, ctx, {
      className: "banner-actions",
      actionKey: (action) => `banner:${keyOf(action)}`,
      linkKey: (link) => `banner-link:${banner.kind}:${link.opens}`,
    }),
  );
}

export function messageActions(
  message,
  ctx,
  { className, actionKey, linkKey },
) {
  const { action, link } = message;
  return action || link
    ? h(
        "div",
        { class: className },
        action
          ? controlButton(action, {
              shape: "button",
              key: actionKey(action.action),
              onPress: (button) => ctx.press(action, button),
            })
          : null,
        link
          ? textLink({
              className: "log-link caption",
              key: linkKey(link),
              text: link.label,
              onActivate: () => ctx.openLink(link.opens),
            })
          : null,
      )
    : null;
}

/** the banners that lead the scrolling list, over every tab. */
export function banners(list, ctx) {
  return list.map((banner) =>
    h(
      "section",
      { class: "banner", "data-kind": banner.kind },
      bannerMark(banner),
      bannerBody(banner, ctx),
    ),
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

/**
 * the footer: GitHub's request budget, the image lines and warnings, the configuration
 * path, and the note.
 */
export function footer(model, configuration = null, expanded = false) {
  return h(
    "footer",
    { class: expanded ? "footer config-expanded" : "footer" },
    model.github.map((line) =>
      h("p", { class: "caption low wrap github-line", text: line }),
    ),
    model.image_lines.map((line) =>
      h("p", { class: "caption low", text: line }),
    ),
    model.warnings.map((line) =>
      h(
        "p",
        { class: "caption warning" },
        icon("warning", 16),
        h("span", { text: line }),
      ),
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

// checks the browser's layout, computed colours and accessibility tree, rather
// than inferring any of them from the page's document-building stand-in.

import assert from "node:assert/strict";

/**
 * checks the laid-out page: the size scale, overflow, text contrast, field boundaries and keyboard
 * focus. the page is the main window, the confirmation window, or the main window with its dialog.
 */
export async function geometryAndContrast(page) {
  const result = await page.evaluate(() => {
    const rgb = (text) => {
      const parts = text.match(/[\d.]+/g).map(Number);
      return [...parts.slice(0, 3), parts[3] ?? 1];
    };
    const over = (a, b) =>
      a.slice(0, 3).map((channel, i) => channel * a[3] + b[i] * (1 - a[3]));
    const background = (element) => {
      const parents = [];
      for (let node = element; node; node = node.parentElement)
        parents.unshift(node);
      return parents.reduce(
        (colour, node) =>
          over(rgb(getComputedStyle(node).backgroundColor), colour),
        [255, 255, 255],
      );
    };
    const luminance = (colour) =>
      colour
        .map((channel) => {
          const value = channel / 255;
          return value <= 0.04045
            ? value / 12.92
            : ((value + 0.055) / 1.055) ** 2.4;
        })
        .reduce(
          (sum, value, i) => sum + value * [0.2126, 0.7152, 0.0722][i],
          0,
        );
    const contrast = (a, b) => {
      const values = [luminance(a), luminance(b)].sort((x, y) => x - y);
      return (values[1] + 0.05) / (values[0] + 0.05);
    };
    const issues = [];
    const width = document.documentElement.clientWidth;
    // the page's `html`, `body` and `.window` hold no padding, margin, gap or corner
    const roots = "#app, #app *, #own, #own *, #layer, #layer *";
    // what the page lays out and a person can see, and the name an issue gives it
    const shown = [...document.querySelectorAll(roots)].filter(
      (element) => !element.closest(".vh") && element.getClientRects().length,
    );
    const describe = (element) => element.dataset.key ?? element.className;
    const holdsText = (element) =>
      [...element.childNodes].some(
        (node) => node.nodeType === Node.TEXT_NODE && node.textContent.trim(),
      ) || element.matches("input:not([type=checkbox]),textarea,select");
    let lowestText = Infinity;
    let lowestBorder = Infinity;
    for (const element of shown) {
      const rect = element.getBoundingClientRect();
      const style = getComputedStyle(element);
      const name = describe(element);
      if (
        rect.left < -1 ||
        rect.right > width + 1 ||
        (element.scrollWidth > element.clientWidth + 2 &&
          style.overflowX === "hidden")
      )
        issues.push(`overflow: ${name}`);
      if (holdsText(element)) {
        const ratio = contrast(
          over(rgb(style.color), background(element)),
          background(element),
        );
        lowestText = Math.min(lowestText, ratio);
        if (ratio < 4.5)
          issues.push(`text contrast ${ratio.toFixed(2)}: ${name}`);
      }
      if (element.matches(".config-input")) {
        const border = rgb(style.borderTopColor);
        const ratio = Math.min(
          contrast(over(border, background(element)), background(element)),
          contrast(
            over(border, background(element.parentElement)),
            background(element.parentElement),
          ),
        );
        lowestBorder = Math.min(lowestBorder, ratio);
        if (parseFloat(style.borderTopWidth) === 0 || ratio < 3)
          issues.push(`border contrast ${ratio.toFixed(2)}: ${name}`);
      }
    }
    // the size scale: control and row heights, the 24 px targets and the text pairs
    const controlHeights = [
      [".button,.tab,.field,textarea", 28],
      [".pill", 24],
      [".dialog-button", 32],
    ];
    const minimumRow = 32;
    const minimumTarget = 24;
    const checkboxSize = 16;
    const iconSize = 16;
    const checkboxClearance = 4;
    const textPairs = ["13/18", "12/16", "14/20", "17/22"];
    // Chromium computes line-height: normal on a select, so the page cannot set it; the
    // select's size still has to be one of the scale's
    const lineHeightUnset = "select";
    // text targets lifted to the minimum by a padding that a margin of the opposite sign
    // takes back
    const padded = [".run-link", ".log-link", ".set-label", ".config-checkbox"];
    // padding, margin and gaps take the steps (a margin of the opposite sign counts by its
    // size), corners take the radii or are fully round
    const spaceSteps = [0, 4, 8, 12, 16, 24];
    const radii = [0, 4, 6, 8];
    const fullRadius = 100;
    // the shapes the scale draws fully round: every radius of each is one
    const fullShapes = ".pill,.tabs,.tab,.chip,.config-chip";
    const spaceProperties = [
      ...["top", "right", "bottom", "left"].flatMap((side) => [
        `padding-${side}`,
        `margin-${side}`,
      ]),
      "row-gap",
      "column-gap",
    ];
    const radiusProperties = [
      "top-left",
      "top-right",
      "bottom-right",
      "bottom-left",
    ].map((corner) => `border-${corner}-radius`);
    // a value outside those sets stands only by one of these rules: an icon's spacing and
    // corners are not read at all, and each other rule covers the one property and value
    // of the elements it names
    const exemptions = {
      icon: (element) => element.closest("svg"),
      // the ring's 2 px and the dot's 5 px margin, and both marks' round corners
      "status mark": (element, property, value, written) =>
        (property.startsWith("margin") &&
          ((element.matches(".ring") && value === 2) ||
            (element.matches(".dot") && value === 5))) ||
        (property.endsWith("-radius") &&
          element.matches(".ring,.dot") &&
          written === "50%"),
      "card note offset": (element, property, value) =>
        element.matches(".card-note") &&
        property === "padding-left" &&
        value === 44,
      "checkbox offset": (element, property, value) =>
        element.matches(".check,.config-checkbox input") &&
        property === "margin-top" &&
        value === 1,
      "macOS header offset": (element, property, value) =>
        element.matches(':root[data-platform="macos"] .header') &&
        property === "padding-left" &&
        value === 88,
      "label target lift": (element, property, value) =>
        element.matches(".set-label,.config-checkbox") &&
        ((["padding-top", "padding-bottom"].includes(property) &&
          value === 3) ||
          (["margin-top", "margin-bottom"].includes(property) && value === -3)),
    };
    const exempted = Object.fromEntries(
      Object.keys(exemptions).map((rule) => [rule, 0]),
    );
    // whether a value outside the scale stands by a rule, which is counted when it does
    const exemptedBy = (element, property, value, written) => {
      const rule = Object.keys(exemptions).find((name) =>
        exemptions[name](element, property, value, written),
      );
      if (rule) exempted[rule]++;
      return Boolean(rule);
    };
    const probeText = 40;
    const probeLine = 48;
    const tolerance = 0.01;
    const isCheckbox = (element) => element.matches("input[type=checkbox]");
    const isTarget = (element) =>
      element.matches(
        "button,select,textarea,input:not([type=hidden]),[role=link],[role=button],[role=tab]",
      ) ||
      (element.matches("label") && element.control?.type === "checkbox");
    const targets = shown.filter(isTarget);
    // the part of an element a scroll region shows, or null when it shows none
    const visibleRect = (element) => {
      let { left, top, right, bottom } = element.getBoundingClientRect();
      for (let node = element.parentElement; node; node = node.parentElement) {
        const { overflowX, overflowY } = getComputedStyle(node);
        if (overflowX === "visible" && overflowY === "visible") continue;
        const clip = node.getBoundingClientRect();
        left = Math.max(left, clip.left);
        top = Math.max(top, clip.top);
        right = Math.min(right, clip.right);
        bottom = Math.min(bottom, clip.bottom);
      }
      return left < right && top < bottom ? { left, top, right, bottom } : null;
    };
    const gap = (a, b) =>
      Math.hypot(
        Math.max(0, b.left - a.right, a.left - b.right),
        Math.max(0, b.top - a.bottom, a.top - b.bottom),
      );
    const present = Object.fromEntries(padded.map((kind) => [kind, 0]));
    const tested = { ...present };
    let smallestTarget = Infinity;
    let shortestRow = Infinity;
    let smallestFont = Infinity;
    let smallestLine = Infinity;
    for (const element of shown) {
      const rect = element.getBoundingClientRect();
      const style = getComputedStyle(element);
      const name = describe(element);
      for (const [selector, height] of controlHeights)
        if (element.matches(selector)) {
          if (
            parseFloat(style.minHeight) !== height ||
            rect.height < height - tolerance
          )
            issues.push(
              `control height ${style.minHeight} min, ${rect.height} laid out, ${height} required: ${name}`,
            );
          // a height is a minimum only if a taller text makes the control grow; a
          // select ignores the line height, so the size is raised with it
          for (const [property, value] of [
            ["font-size", `${probeText}px`],
            ["line-height", `${probeLine}px`],
          ])
            element.style.setProperty(property, value, "important");
          const grown = element.getBoundingClientRect().height;
          element.style.removeProperty("font-size");
          element.style.removeProperty("line-height");
          if (grown < probeText - tolerance)
            issues.push(
              `control height is not a minimum, ${grown} with ${probeText} px text: ${name}`,
            );
        }
      if (isCheckbox(element)) {
        if (
          Math.abs(rect.width - checkboxSize) > tolerance ||
          Math.abs(rect.height - checkboxSize) > tolerance
        )
          issues.push(
            `checkbox ${rect.width} x ${rect.height}, ${checkboxSize} required: ${name}`,
          );
        const own = visibleRect(element);
        for (const other of targets) {
          if (other === element || element.closest("label") === other) continue;
          const there = visibleRect(other);
          if (!own || !there) continue;
          const distance = gap(own, there);
          if (distance < checkboxClearance)
            issues.push(
              `checkbox ${distance.toFixed(1)} px from another target, ${checkboxClearance} required: ${name} near ${describe(other)}`,
            );
        }
      } else if (isTarget(element)) {
        smallestTarget = Math.min(smallestTarget, rect.height);
        for (const side of ["height", "width"])
          if (rect[side] < minimumTarget - tolerance)
            issues.push(
              `target ${side} ${rect[side]}, ${minimumTarget} required: ${name} ${element.textContent.trim().slice(0, 20)}`,
            );
        const kind = padded.find((selector) => element.matches(selector));
        const seen = visibleRect(element);
        // a target that no part of shows is not in view, and is not tested
        if (kind && seen && seen.bottom > 0 && seen.top < innerHeight)
          present[kind]++;
        if (kind) {
          // the padding must not grow the row around the target
          const row = element.closest(".row,.set-row") ?? element.parentElement;
          const withPadding = row.getBoundingClientRect().height;
          for (const property of ["padding-block", "margin-block"])
            element.style.setProperty(property, "0", "important");
          const without = row.getBoundingClientRect().height;
          for (const property of ["padding-block", "margin-block"])
            element.style.removeProperty(property);
          if (Math.abs(withPadding - without) > tolerance)
            issues.push(
              `target grew its row to ${withPadding}, from ${without} without its padding and margin: ${name}`,
            );
        }
        // a label or link has to answer a click along its whole height, not only the
        // part its neighbours leave clear; one a scroll region or the viewport cuts
        // off is not tested
        if (
          element.matches("label,[role=link]") &&
          seen &&
          seen.top === rect.top &&
          seen.bottom === rect.bottom &&
          rect.top >= 0 &&
          rect.bottom <= innerHeight
        ) {
          if (kind) tested[kind]++;
          for (const y of [rect.top + 1, rect.bottom - 1]) {
            const hit = document.elementFromPoint(
              (rect.left + rect.right) / 2,
              y,
            );
            if (hit && !element.contains(hit) && !hit.closest("[role=tooltip]"))
              issues.push(
                `target covered at y ${y - rect.top}: ${name} under ${describe(hit)}`,
              );
          }
        }
      }
      for (const property of spaceProperties) {
        const value = style.getPropertyValue(property);
        if (value === "normal" || value === "auto") continue;
        const size = parseFloat(value);
        if (
          !spaceSteps.includes(Math.abs(size)) &&
          !exemptedBy(element, property, size, value)
        )
          issues.push(
            `spacing ${property} ${value} is not a scale step: ${name}`,
          );
      }
      for (const property of radiusProperties) {
        const value = style.getPropertyValue(property);
        // an elliptical corner is written as two radii, and each has to be on the scale
        const parts = value.split(" ");
        const isFull = (part) =>
          !part.endsWith("%") && parseFloat(part) >= fullRadius;
        const outside = parts.some(
          (part) =>
            part.endsWith("%") ||
            !(radii.includes(parseFloat(part)) || isFull(part)),
        );
        if (outside && !exemptedBy(element, property, parseFloat(value), value))
          issues.push(
            `radius ${property} ${value} is not a scale radius: ${name}`,
          );
        if (element.matches(fullShapes) && !parts.every(isFull))
          issues.push(`radius ${property} ${value} is not full: ${name}`);
      }
      if (element.matches(".diagnostic .m > *")) {
        const { marginLeft, marginRight } = style;
        const column =
          rect.width + parseFloat(marginLeft) + parseFloat(marginRight);
        if (Math.abs(column - iconSize) > tolerance)
          issues.push(
            `diagnostic mark ${column} px wide, ${iconSize} required: ${name}`,
          );
      }
      if (element.matches(".row,.set-row,.token-row")) {
        shortestRow = Math.min(shortestRow, rect.height);
        if (rect.height < minimumRow - tolerance)
          issues.push(
            `row height ${rect.height}, ${minimumRow} required: ${name}`,
          );
      }
      if (holdsText(element) && !element.matches("option")) {
        const size = parseFloat(style.fontSize);
        const exempt = element.matches(lineHeightUnset);
        const line = exempt ? null : parseFloat(style.lineHeight);
        const pair = `${size}/${line}`;
        smallestFont = Math.min(smallestFont, size);
        if (!exempt) smallestLine = Math.min(smallestLine, line);
        if (!(size >= 12 && (exempt || line >= 16)))
          issues.push(`text ${style.fontSize}/${style.lineHeight}: ${name}`);
        else if (
          !(exempt
            ? textPairs.some((entry) => entry.startsWith(`${size}/`))
            : textPairs.includes(pair))
        )
          issues.push(
            `text ${style.fontSize}/${style.lineHeight} is not a scale pair: ${name}`,
          );
      }
    }
    for (const kind of padded)
      if (present[kind] && !tested[kind])
        issues.push(
          `no ${kind} was hit-tested: each in view is cut off by a scroll region or the viewport`,
        );
    const focus = document.activeElement;
    let focusContrast = null;
    if (focus?.matches(":focus-visible") && focus.closest("#app,#own,#layer")) {
      const style = getComputedStyle(focus);
      const behind = background(focus.parentElement);
      focusContrast = contrast(over(rgb(style.outlineColor), behind), behind);
      if (
        style.outlineStyle === "none" ||
        parseFloat(style.outlineWidth) < 3 ||
        focusContrast < 3
      )
        issues.push(`focus contrast ${focusContrast}: ${focus.dataset.key}`);
    }
    const tooltip = document.querySelector('[role="tooltip"]');
    if (tooltip) {
      const box = tooltip.getBoundingClientRect();
      let top = 0;
      let bottom = innerHeight;
      for (let node = tooltip.parentElement; node; node = node.parentElement) {
        if (/auto|scroll|hidden/.test(getComputedStyle(node).overflowY)) {
          const clip = node.getBoundingClientRect();
          top = Math.max(top, clip.top);
          bottom = Math.min(bottom, clip.bottom);
        }
      }
      if (box.top < top - 1 || box.bottom > bottom + 1)
        issues.push(
          `tooltip clipped by its scroll region: ${box.top}-${box.bottom} in ${top}-${bottom}`,
        );
    }
    if (document.documentElement.scrollWidth !== width)
      issues.push("overflow: document");
    // the main window's footer and pool area; the confirmation window has neither
    const footerElement = document.querySelector(".footer");
    if (footerElement) {
      const footer = footerElement.getBoundingClientRect();
      // the full-window message has no list to collapse
      const scroller = document
        .querySelector(".scroller")
        ?.getBoundingClientRect();
      const bottom =
        document.querySelector(".config-bar")?.getBoundingClientRect() ??
        footer;
      const collapsed = scroller
        ? scroller.height < 40 || scroller.bottom > bottom.top + 1
        : !document.querySelector(".full");
      if (footer.bottom > innerHeight + 1 || collapsed)
        issues.push(
          "vertical layout: unreachable footer or collapsed/overlaid pool area",
        );
    }
    // a dialog lies wholly inside the window and nothing scrolls; the rects are compared
    // because a window that centres an overflowing dialog cuts both ends off and leaves the
    // document's scroll height at the window's
    const dialog = document.querySelector(".dialog");
    if (dialog) {
      const box = dialog.getBoundingClientRect();
      if (
        box.top < -tolerance ||
        box.left < -tolerance ||
        box.bottom > innerHeight + tolerance ||
        box.right > innerWidth + tolerance ||
        document.body.scrollHeight > innerHeight + tolerance
      )
        issues.push(
          `dialog does not fit the window: ${box.top}-${box.bottom} in 0-${innerHeight}, ${box.left}-${box.right} in 0-${innerWidth}, body scrolls to ${document.body.scrollHeight}`,
        );
    }
    return {
      issues,
      lowestText,
      lowestBorder: Number.isFinite(lowestBorder) ? lowestBorder : null,
      focusContrast,
      exempted,
      smallestTarget: Number.isFinite(smallestTarget) ? smallestTarget : null,
      shortestRow: Number.isFinite(shortestRow) ? shortestRow : null,
      smallestFontSize: Number.isFinite(smallestFont) ? smallestFont : null,
      smallestLineHeight: Number.isFinite(smallestLine) ? smallestLine : null,
    };
  });
  assert.deepEqual(result.issues, [], result.issues.join("\n"));
  return result;
}

/**
 * the heights of the header and the footer, which together must stay within `bound`; the
 * window is at its default size, with the editor offered and nothing open, and focus where
 * the page puts it at load. `imageLines` is how many image lines the footer draws.
 */
export async function bandHeights(page, bound, imageLines) {
  // the bound is about a footer that holds the editor's part with both of its lines, the
  // budget line and the image lines
  for (const [selector, expected] of [
    [".footer .config-footer", 1],
    [".footer .config-texts > p", 2],
    [".footer .github-line", 1],
    [".footer > .caption.low:not(.wrap)", imageLines],
  ]) {
    const found = await page.locator(selector).count();
    assert.equal(
      found,
      expected,
      `the footer has ${found} of ${selector}, ${expected} expected`,
    );
  }
  const heights = await page.evaluate(() => ({
    header: document.querySelector(".header").getBoundingClientRect().height,
    footer: document.querySelector(".footer").getBoundingClientRect().height,
  }));
  const total = heights.header + heights.footer;
  assert.ok(
    total <= bound,
    `header and footer take ${total} px (${heights.header} and ${heights.footer}), at most ${bound} allowed`,
  );
  return { ...heights, total };
}

/**
 * the footer's buttons sit under its two lines of text when `under` is true, as they do in a
 * narrow window, and beside them otherwise.
 */
export async function footerButtonsPlace(page, under) {
  const { texts, buttons } = await page.evaluate(() => {
    const box = (selector) =>
      document.querySelector(`.footer ${selector}`)?.getBoundingClientRect();
    return {
      texts: box(".config-texts")?.bottom,
      buttons: box(".config-buttons")?.top,
    };
  });
  assert.ok(
    texts !== undefined && buttons !== undefined,
    "the footer has no text and buttons to place",
  );
  assert.equal(
    buttons >= texts,
    under,
    `the footer's buttons start at ${buttons} and its text ends at ${texts}, so they are ${under ? "beside" : "under"} it`,
  );
}

/**
 * the budget line's "15 s" stays on one line even where the line wraps there: the line is
 * narrowed to just the text through the "15", where a plain space would let the "s" drop.
 */
export async function budgetLineKeepsItsInterval(page) {
  const found = await page.evaluate(() => {
    const line = document.querySelector(".github-line");
    const text = line?.firstChild;
    const at = text?.data.search(/15[\s\u00a0]s/);
    if (!(at >= 0)) return null;
    const range = document.createRange();
    range.setStart(text, 0);
    range.setEnd(text, at + 2);
    line.style.width = "max-content";
    const through = range.getBoundingClientRect().width;
    line.style.width = `${Math.ceil(through)}px`;
    range.setStart(text, at);
    range.setEnd(text, at + 4);
    const lines = new Set([...range.getClientRects()].map((rect) => rect.top));
    line.style.width = "";
    return lines.size;
  });
  assert.notEqual(
    found,
    null,
    "the footer has no budget line with its interval",
  );
  assert.equal(found, 1, "the budget line breaks between 15 and s");
}

/**
 * each count in the header's context line stays on one line with the word after it: for
 * each one, the line is narrowed to just the text through the count's number, where a
 * plain space would let the word drop to the next line. `counts` is how many the line
 * holds. The hyphen in "on-demand" still lets that word break after "on-", which this
 * does not check: it measures only the number, its space and the word's first letter.
 */
export async function contextLineKeepsItsCounts(page, counts) {
  const found = await page.evaluate(() => {
    const line = document.querySelector(".header .summary .description");
    const text = line?.firstChild;
    if (!text) return null;
    const pattern =
      /\d+[\s\u00a0](?=pools?\b|skipped|on-demand|running jobs?\b|runners?\b|times\b)/g;
    const spans = [...text.data.matchAll(pattern)].map((match) => ({
      lead: match[0],
      at: match.index,
    }));
    const range = document.createRange();
    const lines = spans.map(({ lead, at }) => {
      range.setStart(text, 0);
      range.setEnd(text, at + lead.length - 1);
      line.style.width = "max-content";
      const through = range.getBoundingClientRect().width;
      line.style.width = `${Math.ceil(through)}px`;
      range.setStart(text, at);
      range.setEnd(text, at + lead.length + 1);
      return {
        lead: lead.replace("\u00a0", "\\u00a0"),
        lines: new Set([...range.getClientRects()].map((rect) => rect.top))
          .size,
      };
    });
    line.style.width = "";
    return lines;
  });
  assert.notEqual(found, null, "the header has no context line");
  assert.equal(found.length, counts, "the context line's counts");
  for (const { lead, lines } of found)
    assert.equal(
      lines,
      1,
      `the context line breaks between the count "${lead}" and its word`,
    );
}

/**
 * the text of each element `selector` picks on the page and the lines it takes, which
 * are the distinct tops of its text's boxes.
 */
function linesOf(page, selector) {
  return page.evaluate((picked) => {
    const range = document.createRange();
    return [...document.querySelectorAll(picked)].map((element) => {
      range.selectNodeContents(element);
      return {
        text: element.textContent,
        lines: new Set(
          [...range.getClientRects()].map((rect) => Math.round(rect.top)),
        ).size,
      };
    });
  }, selector);
}

/**
 * each label of an always-on card's labels line, its comma with it, stays on one line
 * where the line wraps, except the labels named in `wider`, which are wider than the
 * line and so break inside; returns how many labels the page draws.
 */
export async function labelsStayWhole(page, wider = []) {
  const found = await linesOf(page, ".card-labels .pool-label");
  for (const { text, lines } of found)
    if (!wider.includes(text))
      assert.equal(lines, 1, `a label breaks across lines: ${text}`);
  return found.length;
}

/** how many lines the `at`th labels line on the page takes. */
export async function labelsLineLines(page, at) {
  return (await linesOf(page, ".card-labels"))[at].lines;
}

/** "Labels: " is in another tone than the labels after it, on the page's first labels list. */
export async function labelsLeadIsLow(page) {
  const [lead, last] = await page.evaluate(() => {
    // the not-reported sentence is all lead, so the first line that lists a label
    const line = [...document.querySelectorAll(".card-labels")].find(
      (element) => element.querySelector(".pool-label"),
    );
    return [line.firstElementChild, line.lastElementChild].map(
      (element) => getComputedStyle(element).color,
    );
  });
  assert.notEqual(lead, last, '"Labels: " is not in the low tone');
}

/** checks Chromium's names and descriptions against fields and the fixture's pool names. */
export async function accessibility(page, poolNames = ["app", "site", "docs"]) {
  const session = await page.context().newCDPSession(page);
  try {
    const { root } = await session.send("DOM.getDocument");
    const { nodeIds } = await session.send("DOM.querySelectorAll", {
      nodeId: root.nodeId,
      selector: ".config-input",
    });
    const { nodes } = await session.send("Accessibility.getFullAXTree");
    for (const nodeId of nodeIds) {
      const { node } = await session.send("DOM.describeNode", { nodeId });
      const attributes = Object.fromEntries(
        Array.from({ length: node.attributes.length / 2 }, (_, i) =>
          node.attributes.slice(i * 2, i * 2 + 2),
        ),
      );
      const expected = await page
        .locator(`[id=${JSON.stringify(attributes.id)}]`)
        .evaluate((element) => ({
          name: element.labels?.[0]?.textContent,
          description: document.getElementById(
            element.getAttribute("aria-describedby"),
          )?.textContent,
        }));
      assert.ok(expected.name, "field has no visible label");
      assert.ok(expected.description, "field has no description");
      const accessible = nodes.find(
        (entry) =>
          entry.backendDOMNodeId === node.backendNodeId && !entry.ignored,
      );
      assert.ok(
        accessible,
        `field missing from accessibility tree: ${expected.name}`,
      );
      assert.equal(
        accessible.name?.value,
        expected.name,
        "field accessible name differs from visible label",
      );
      assert.equal(
        accessible.description?.value,
        expected.description,
        "field accessible description lost its problem or reason",
      );
    }
    const headings = nodes
      .filter((node) => !node.ignored && node.role?.value === "heading")
      .map((node) => node.name?.value);
    for (const text of poolNames)
      assert.ok(
        headings.includes(text),
        `pool missing its heading role: ${text}`,
      );
    return { fields: nodeIds.length, headings: headings.length };
  } finally {
    await session.detach();
  }
}

/**
 * checks Chromium's tree for each Settings checkbox the recorded view lists: its name
 * is its visible label, it reports itself disabled, and its description holds the
 * reason it cannot be changed.
 */
export async function settingsAccessibility(page, rows, reason) {
  const session = await page.context().newCDPSession(page);
  try {
    const { root } = await session.send("DOM.getDocument");
    const { nodeIds } = await session.send("DOM.querySelectorAll", {
      nodeId: root.nodeId,
      selector: "[data-key^='setting:']",
    });
    assert.equal(
      nodeIds.length,
      rows.length,
      "the Settings tab does not show every setting of the recorded view",
    );
    const { nodes } = await session.send("Accessibility.getFullAXTree");
    for (const [index, nodeId] of nodeIds.entries()) {
      const { node } = await session.send("DOM.describeNode", { nodeId });
      const row = rows[index];
      const accessible = nodes.find(
        (entry) =>
          entry.backendDOMNodeId === node.backendNodeId && !entry.ignored,
      );
      assert.ok(
        accessible,
        `setting missing from accessibility tree: ${row.label}`,
      );
      assert.equal(accessible.role?.value, "checkbox", row.label);
      assert.equal(accessible.name?.value, row.label, "setting name");
      assert.equal(
        accessible.properties?.find((entry) => entry.name === "disabled")?.value
          .value,
        true,
        `setting not reported disabled: ${row.label}`,
      );
      assert.ok(
        accessible.description?.value.includes(reason),
        `setting description lost its reason: ${row.label}`,
      );
    }
    return { settings: nodeIds.length };
  } finally {
    await session.detach();
  }
}

/**
 * checks Chromium's tree for the link of a message that names the log folder: the page
 * has the one link, under `linkKey`, and it is named by its visible text.
 */
export async function messageLink(page, linkKey, text) {
  const session = await page.context().newCDPSession(page);
  try {
    const { root } = await session.send("DOM.getDocument");
    const { nodeIds } = await session.send("DOM.querySelectorAll", {
      nodeId: root.nodeId,
      selector: `[data-key=${JSON.stringify(linkKey)}]`,
    });
    assert.equal(nodeIds.length, 1, "the page has no Open Log Folder link");
    const { node } = await session.send("DOM.describeNode", {
      nodeId: nodeIds[0],
    });
    const { nodes } = await session.send("Accessibility.getFullAXTree");
    const links = nodes.filter(
      (entry) => !entry.ignored && entry.role?.value === "link",
    );
    const accessible = links.find(
      (entry) => entry.backendDOMNodeId === node.backendNodeId,
    );
    assert.ok(accessible, "the Open Log Folder link is not a link in the tree");
    assert.equal(links.length, 1, "the page has another link");
    assert.equal(accessible.name?.value, text, "the link's accessible name");
    return { link: accessible.name.value };
  } finally {
    await session.detach();
  }
}

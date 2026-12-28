// The page a Word file is shown in: sheets of paper, a bar, and what is typed told to Pier (src/document/page.rs writes it
// in the file). The browser itself cuts the text in pages; this puts the paper, the headers and the notes around it.
"use strict";
const $ = (id) => document.getElementById(id);
const data = JSON.parse($("data").textContent);
const [doc, desk, bar] = [$("doc"), $("desk"), $("bar")];
const PT = 96 / 72, DESK = 16;
const sections = [...document.querySelectorAll("section")];
const flows = sections.map((s) => s.querySelector(".flow"));
const tell = (what) => window.ipc && window.ipc.postMessage(JSON.stringify(what));
const all = (at, what) => [...at.querySelectorAll(what)];
const up = (node, what) => (node && (node.nodeType === 1 ? node : node.parentElement))?.closest(what) ?? null;
const make = (name, more = {}) => Object.assign(document.createElement(name), more);
const isText = (n) => n.nodeType === 3;

// ------------------------------------------------------------------------------------------------------------- the colours

function colors(c) {
  for (const [name, value] of Object.entries(c)) if (typeof value === "string") document.documentElement.style.setProperty("--" + name, value);
  document.documentElement.style.colorScheme = c.dark ? "dark" : "light";
}
try { colors(JSON.parse($("colors").textContent)); } catch {}

// The height of a line of each font, which Word goes by.
{
  const probe = make("div", { textContent: "Ag" });
  probe.style.cssText = "position:absolute;visibility:hidden;font-size:200px;line-height:normal;white-space:nowrap";
  document.body.append(probe);
  data.fonts.forEach((family, i) => {
    probe.style.fontFamily = family;
    document.documentElement.style.setProperty("--f" + i, String(probe.offsetHeight / 200));
  });
  probe.remove();
}

// ------------------------------------------------------------------------------------------------------------- the layout

const known = (p) => data.known[/(?:^| )c(\d+)/.exec(p.className)?.[1]] ?? { before: 0, after: 0, tabs: [] };
/** The blocks in a place, those of a section with columns included. */
const blocks = (at) => [...at.children].flatMap((n) => (n.classList.contains("cols") ? blocks(n) : n.classList.contains("ends") ? [] : [n]));

/** The room between paragraphs: what the upper asks for and what the lower does. */
function space(at) {
  let above = null;
  const inside = at.matches("td, .s, .head, .foot, .notes div");
  const list = blocks(at).filter((n) => !n.hidden);
  list.forEach((n, i) => {
    if (n.tagName !== "P") { if (n.tagName === "TABLE") above = null; else above = n.lastElementChild?.lastElementChild ?? null; return; }
    const [me, last] = [known(n), above?.tagName === "P" ? known(above) : null];
    const same = last && above.dataset.s === n.dataset.s;
    let gap = same && me.tight ? 0 : me.before;
    if (last) gap += same && last.tight ? 0 : last.after;
    const joined = !!last && me.edged && last.edged && above.className.match(/c\d+/)[0] === n.className.match(/c\d+/)[0];
    n.classList.toggle("j", joined);
    if (last) above.classList.toggle("jj", joined);
    // Inside a frame of the same looks, the room is part of it.
    set(n, "marginTop", joined ? "0" : gap + "pt");
    set(n, "paddingTop", joined && gap ? gap + "pt" : "");
    if (joined && gap) n.style.setProperty("padding-top", gap + "pt", "important");
    const next = list[i + 1];
    set(n, "marginBottom", (inside && !next) || next?.tagName === "TABLE" ? me.after + "pt" : "0");
    above = n;
  });
}
function set(node, name, value) { if (node.style[name] !== value) node.style[name] = value; }

/** Whether a paragraph's own letters count in its lines: only when it has no others. */
function strut(p) {
  const bare = [...p.childNodes].some((n) => (isText(n) && n.data) || n.nodeName === "BR");
  if (p.hasAttribute("data-k") === bare) p.toggleAttribute("data-k", !bare);
}

function number(n, kind) {
  const letters = (n) => (n > 0 ? String.fromCharCode(97 + ((n - 1) % 26)).repeat(Math.floor((n - 1) / 26) + 1) : "");
  const roman = (n) => [[1000, "m"], [900, "cm"], [500, "d"], [400, "cd"], [100, "c"], [90, "xc"], [50, "l"], [40, "xl"], [10, "x"], [9, "ix"], [5, "v"], [4, "iv"], [1, "i"]]
    .reduce((out, [v, s]) => { while (n >= v) { out += s; n -= v; } return out; }, "");
  switch (kind) {
    case "lowerLetter": return letters(n);
    case "upperLetter": return letters(n).toUpperCase();
    case "lowerRoman": return roman(n);
    case "upperRoman": return roman(n).toUpperCase();
    case "decimalZero": return String(n).padStart(2, "0");
    case "none": return "";
    default: return String(n);
  }
}

function numbers(root) {
  const at = {}, seen = {};
  for (const p of all(root, "p[data-n]")) {
    const [id, l] = p.dataset.n.split(":"), level = +l;
    const list = data.lists[id];
    if (!list) continue;
    const counts = (at[list.kind] ??= []);
    if (!seen[id]) {
      seen[id] = true;
      list.again.forEach((n, i) => { if (n !== null) counts[i] = n - 1; });
    }
    list.levels.forEach((v, i) => { if (i < level && counts[i] === undefined) counts[i] = v[0]; });
    counts[level] = (counts[level] ?? list.levels[level][0] - 1) + 1;
    counts.length = level + 1;
    const [, kind, text] = list.levels[level];
    const label = kind === "bullet" ? text : text.replace(/%(\d)/g, (_, n) => number(counts[n - 1] ?? list.levels[n - 1]?.[0] ?? 1, list.levels[n - 1]?.[1]));
    if (p.dataset.label !== label) p.dataset.label = label;
  }
}

/** The width of each tab: to the next stop of its paragraph. */
function tabs(paragraphs) {
  const rows = paragraphs.map((p) => {
    const list = all(p, ".t").filter((t) => up(t, "p") === p);
    return { p, list, stops: known(p).tabs.map(([x, kind, leader]) => [x * PT, kind, leader]) };
  }).filter((r) => r.list.length);
  rows.forEach((r) => r.list.forEach((t) => set(t, "width", "1px")));
  // One after the other in a line; all lines at once.
  for (let i = 0; rows.some((r) => r.list[i]); i++) {
    const found = rows.filter((r) => r.list[i]).map((r) => {
      const t = r.list[i], line = t.getBoundingClientRect(), box = r.p.getBoundingClientRect();
      const css = getComputedStyle(r.p);
      const hang = parseFloat(css.paddingLeft) - Math.max(0, parseFloat(css.borderLeftWidth) ? parseFloat(css.marginLeft) * -1 : 0);
      const left = box.left / scale + (parseFloat(css.borderLeftWidth) ? -parseFloat(css.marginLeft) : 0);
      const x = line.left / scale - left, wide = r.p.offsetWidth - parseFloat(css.paddingRight);
      if (t.dataset.to) return [t, wide - x - after(t, r.list[i + 1]), ""];
      let stop = r.stops.find((s) => s[0] > x + 0.5 && s[1] !== "bar");
      if (parseFloat(css.textIndent) < 0 && hang > x + 0.5 && !(stop && stop[0] < hang)) stop = [hang, "left", ""];
      const step = data.tab * PT;
      stop ??= [(Math.floor((x + 0.5) / step) + 1) * step, "left", ""];
      let width = Math.min(stop[0], Math.max(wide, x + 1)) - x;
      if (stop[1] === "right" || stop[1] === "end" || stop[1] === "decimal") width -= after(t, r.list[i + 1]);
      if (stop[1] === "center") width -= after(t, r.list[i + 1]) / 2;
      return [t, width, stop[2]];
    });
    for (const [t, width, leader] of found) {
      set(t, "width", Math.max(1, width) + "px");
      if (leader && leader !== "none") t.dataset.l = leader; else if (t.dataset.l) delete t.dataset.l;
    }
  }
}
/** The width of the words after a tab, to the next one or the end of the line. */
function after(tab, next) {
  const range = document.createRange();
  const p = up(tab, "p");
  range.setStartAfter(tab);
  if (next) range.setEndBefore(next); else range.setEnd(p, p.childNodes.length);
  const rects = [...range.getClientRects()].filter((r) => r.width);
  if (!rects.length) return 0;
  const line = rects.filter((r) => Math.abs(r.top - rects[0].top) < r.height);
  return (Math.max(...line.map((r) => r.right)) - Math.min(...line.map((r) => r.left))) / scale;
}

/** The words of the drawings, which HTML could not hold in a paragraph. */
function unfold(at) {
  for (let list; (list = all(at, "[data-html]")).length; ) for (const n of list) {
    n.innerHTML = n.dataset.html;
    delete n.dataset.html;
  }
}
unfold(doc);

let scale = 1, wanted = null, pages = 0;
const paper = data.papers.map((p) => Object.fromEntries(Object.entries(p).map(([k, v]) => [k, typeof v === "number" && k !== "first" ? v * PT : v])));

/** A header or a footer, as high as it is. */
function strip(p, kind, html) {
  const node = make("div", { className: kind, innerHTML: html ?? "" });
  node.style.left = p.l + "px";
  node.style.width = p.w - p.l - p.r + "px";
  node.style[kind === "head" ? "top" : "bottom"] = p[kind] + "px";
  return node;
}

/** What each section asks of its headers: measured once, they are not typed in. */
paper.forEach((p, i) => {
  const sheet = make("div", { className: "sheet" });
  sheet.style.cssText = `width:${p.w}px;height:${p.h}px;visibility:hidden`;
  sections[i].style.width = p.w + "px";
  sections[i].append(sheet);
  p.high = [0, 1, 2, 3, 4, 5].map((slot) => {
    if (!p.heads[slot]) return 0;
    const node = strip(p, slot < 3 ? "head" : "foot", p.heads[slot]);
    sheet.replaceChildren(node);
    dress(node);
    return node.offsetHeight + (slot < 3 ? p.head : p.foot);
  });
  sheet.remove();
  const [first, even] = [p.title, data.even];
  p.top = Math.max(p.t, p.high[0], even ? p.high[2] : 0);
  // The first page's own header is often higher.
  p.more = first ? Math.max(p.t, p.high[1]) - p.top : 0;
  if (p.more < 0) [p.top, p.more] = [p.top, 0];
  p.under = Math.max(p.b, p.high[3], even ? p.high[5] : 0, first ? p.high[4] : 0);
  p.room = Math.max(40, p.h - p.top - p.under);
  const flow = flows[i];
  flow.style.cssText = `margin-left:${p.l}px;width:${p.w - p.l - p.r}px;padding-top:${p.top}px;column-height:${p.room}px;row-gap:${p.under + DESK + p.top}px;--more:${p.more}px`;
});

/** What a part of the file that is not typed in needs, once. */
function dress(at) {
  unfold(at);
  space(at);
  all(at, "td, .s").forEach(space);
  all(at, "p").forEach(strut);
  numbers(at);
  tabs(all(at, "p"));
}

/** Where a point of a section is: its page, and how far from the top of that one. */
const step = (p) => p.h + DESK;

function sheets() {
  let total = 0;
  const counts = paper.map((p, i) => Math.max(1, Math.round((flows[i].offsetHeight - p.top + p.under + DESK + p.top) / step(p))));
  const whole = counts.reduce((a, b) => a + b, 0);
  let n = 0;
  paper.forEach((p, i) => {
    const at = sections[i].querySelector(".sheets");
    while (at.children.length > counts[i]) at.lastChild.remove();
    set(sections[i], "height", counts[i] * step(p) - DESK + "px");
    if (p.first !== null) n = p.first - 1;
    for (let k = 0; k < counts[i]; k++) {
      n++; total++;
      const slot = p.title && k === 0 ? 1 : data.even && n % 2 === 0 ? 2 : 0;
      let sheet = at.children[k];
      if (!sheet || sheet.dataset.slot !== String(slot)) {
        const fresh = make("div", { className: "sheet" });
        fresh.dataset.slot = slot;
        fresh.style.cssText = `top:${k * step(p)}px;width:${p.w}px;height:${p.h}px`;
        if (p.heads[slot]) fresh.append(strip(p, "head", p.heads[slot]));
        if (p.heads[slot + 3]) fresh.append(strip(p, "foot", p.heads[slot + 3]));
        if (sheet) sheet.replaceWith(fresh); else at.append(fresh);
        sheet = fresh;
        [...fresh.children].forEach(dress);
        place(fresh, fresh, p);
      }
      if (sheet.dataset.count !== n + "/" + whole) {
        sheet.dataset.count = n + "/" + whole;
        const marks = all(sheet, "[data-count] ").filter((c) => c !== sheet);
        for (const mark of marks) count(mark, n, whole);
        if (marks.length) tabs(all(sheet, "p"));
      }
    }
  });
  // One note less: those after it count anew.
  for (const kind of ["foot", "end"]) all(doc, `.flow [data-note^=${kind}]`).forEach((mark, i) => {
    const text = number(i + 1, kind === "end" ? "lowerRoman" : "decimal");
    if (mark.textContent !== text) mark.textContent = text;
  });
  // Page numbers in the text itself.
  for (const mark of all(doc, ".flow [data-count]")) {
    const spot = where(mark);
    if (spot) count(mark, spot.page + 1, whole);
  }
  pages = whole;
}
function count(mark, page, whole) {
  let at = mark;
  while (at.firstElementChild) at = at.firstElementChild;
  const text = String(mark.dataset.count === "page" ? page : whole);
  if (at.textContent !== text) at.textContent = text;
}
/** The page of a node of the text, in its section, with the page's own corner. */
function where(node) {
  const section = up(node, "section"), i = sections.indexOf(section);
  if (i < 0) return null;
  const box = section.getBoundingClientRect(), r = node.getBoundingClientRect(), p = paper[i];
  const page = Math.max(0, Math.floor((r.top - box.top) / scale / step(p)));
  return { i, p, page, left: box.left, top: box.top + page * step(p) * scale };
}

/** The drawings over or under the words. */
function place(at, sheet, p) {
  for (const d of all(at, ".o > .d[data-at]")) {
    const o = d.parentElement.getBoundingClientRect();
    let spot = { p, left: 0, top: 0 };
    if (sheet) { const s = sheet.getBoundingClientRect(); spot = { p, left: s.left, top: s.top }; } else { spot = where(d.parentElement); if (!spot) continue; }
    const { p: page } = spot, [fx, x, sx, fy, y, sy] = d.dataset.at.split("|");
    const own = up(d.parentElement, "p")?.getBoundingClientRect() ?? o;
    const size = [d.offsetWidth, d.offsetHeight];
    const wide = { page: [0, page.w], leftMargin: [0, page.l], rightMargin: [page.w - page.r, page.r] }[fx] ?? [page.l, page.w - page.l - page.r];
    const high = { page: [0, page.h], topMargin: [0, page.t], bottomMargin: [page.h - page.b, page.b], margin: [page.t, page.h - page.t - page.b] }[fy];
    const align = ([from, room], how, wide) => from + (how === "center" ? (room - wide) / 2 : how === "right" || how === "bottom" || how === "outside" ? room - wide : 0);
    let left = x ? wide[0] + x * PT : align(wide, sx, size[0]);
    if (fx === "character") left = (o.left - spot.left) / scale + x * PT;
    const line = (own.top - spot.top) / scale;
    const top = high ? (y ? high[0] + y * PT : align(high, sy, size[1])) : line + (y ? y * PT : 0);
    set(d, "left", left - (o.left - spot.left) / scale + "px");
    set(d, "top", top - (o.top - spot.top) / scale + "px");
    if (d.parentElement.style.position !== "relative") d.parentElement.style.position = "relative";
  }
}

/** The notes at the foot of their pages: the text gives them the room, line by line. */
function notes() {
  if (!data.notes[0].length) return;
  for (const n of all(doc, "[data-cut]")) { n.style.breakBefore = n.style.widows = ""; n.removeAttribute("data-cut"); }
  all(doc, ".notes").forEach((n) => n.remove());
  flows.forEach((flow, i) => {
    const p = paper[i], marks = all(flow, "[data-note^=foot]");
    let from = 0;
    while (from < marks.length) {
      const { page } = where(marks[from]);
      const sheet = sections[i].querySelector(".sheets").children[page];
      if (!sheet) break;
      const node = strip(p, "foot", "");
      node.className = "notes";
      node.style.bottom = p.under + "px";
      sheet.append(node);
      let to = from;
      while (to < marks.length && where(marks[to]).page === page) {
        const at = make("div", { innerHTML: data.notes[0][+marks[to].dataset.note.slice(4) - 1] ?? "" });
        all(at, "[data-ref]").forEach((r) => (r.textContent = marks[to].textContent));
        node.append(at);
        dress(at);
        const [limit, line] = [p.room - node.offsetHeight - 6, (marks[to].getBoundingClientRect().bottom - where(marks[to]).top) / scale - p.top];
        // Its own line would go to the next page: the note goes with it.
        if (line > limit && to > from) { at.remove(); break; }
        to++;
      }
      shorten(flow, i, page, p.room - node.offsetHeight - 6);
      if (to === from) to++;
      from = to;
    }
  });
}
/** Sends to the next page what is under `room` on `page`. */
function shorten(flow, i, page, room) {
  const p = paper[i], top = sections[i].getBoundingClientRect().top + (page * step(p) + p.top) * scale;
  const [limit, end] = [top + room * scale, top + (p.room + 1) * scale];
  for (const n of all(flow, "p, tr")) {
    if (n.tagName === "P" && up(n, "td") && up(n, ".flow") === flow) continue;
    const lines = [...n.getClientRects()].filter((r) => r.top < end && r.bottom > top);
    if (!lines.length || lines.at(-1).bottom <= limit + 1) continue;
    if (n.tagName === "TR") { n.dataset.cut = ""; n.style.breakBefore = "column"; return; }
    const range = document.createRange();
    range.selectNodeContents(n);
    const bottoms = [...new Set([...range.getClientRects()].filter((r) => r.height).map((r) => Math.round(r.bottom)))].sort((a, b) => a - b);
    const lower = bottoms.filter((b, k) => b > limit && !(bottoms[k + 1] - b < 4));
    const upper = bottoms.filter((b, k) => b <= limit && b > top && !(bottoms[k + 1] - b < 4));
    if (!lower.length) continue;
    n.dataset.cut = "";
    if (upper.length < 2) n.style.breakBefore = "column"; else n.style.widows = lower.length;
    return;
  }
}

/** The notes of the end, after the last words. */
function ends() {
  if (!data.notes[1].length) return;
  const at = make("div", { className: "ends", contentEditable: "false" });
  data.notes[1].forEach((html, i) => {
    const note = make("div", { innerHTML: html });
    all(note, "[data-ref]").forEach((r) => (r.textContent = number(i + 1, "lowerRoman")));
    at.append(note);
    dress(note);
  });
  flows.at(-1).append(at);
}

/** The paper as wide as the pane at most, or as asked. */
function fit() {
  const widest = Math.max(...paper.map((p) => p.w));
  const room = desk.clientWidth - 24;
  const next = wanted ?? Math.min(1, room / widest);
  if (Math.abs(next - scale) > 0.001 || !doc.style.width) {
    const at = (desk.scrollTop + desk.clientHeight / 2) / scale;
    scale = next;
    doc.style.transform = scale === 1 ? "" : `scale(${scale})`;
    if (doc.style.width) queueMicrotask(() => (desk.scrollTop = at * scale - desk.clientHeight / 2));
  }
  doc.style.width = widest + "px";
  const high = sections.reduce((n, s) => n + parseFloat(s.style.height || 0) + DESK, -DESK);
  doc.style.height = high + "px";
  // The scaled page takes the room it is drawn in.
  doc.style.margin = `0 ${widest * (scale - 1)}px ${high * (scale - 1)}px ${Math.max(0, (room - widest * scale) / 2)}px`;
  show("zoom", Math.round(scale * 100) + " %");
}

/** All of it, or what a change touched. */
function layout(touched) {
  quiet(() => {
    const list = touched ? [...touched].filter((p) => p.isConnected) : flows.flatMap((f) => all(f, "p"));
    list.forEach(strut);
    if (touched) new Set(list.map((p) => up(p.parentElement, "[data-c], td, .s, .flow"))).forEach((at) => at && space(at));
    else flows.forEach((f) => { space(f); all(f, "td, .s, [data-c]").forEach(space); });
    numbers(doc);
    tabs(list);
    sheets();
    fit();
    place(doc);
  });
  clearTimeout(layout.later);
  if (data.notes[0].length) {
    const later = () => {
      const from = performance.now();
      quiet(() => { notes(); sheets(); fit(); place(doc); });
      layout.cost = performance.now() - from;
    };
    // With each letter while that is quick, else once the typing stops.
    if (touched && layout.cost > 3) layout.later = setTimeout(later, 400); else later();
  }
}

// --------------------------------------------------------------------------------------------- what changed, and undoing it

const observer = new MutationObserver(note);
const WATCH = { subtree: true, childList: true, characterData: true, characterDataOldValue: true, attributes: true, attributeOldValue: true,
  attributeFilter: ["class", "style", "data-s", "data-ns", "data-n", "data-nl", "data-al"] };
/** The steps done and undone; what the last one was, to add letters to it. */
let done = [], undone = [], open = null, before = null;

/** Changes of the layout are not the user's. */
function quiet(work) {
  note(observer.takeRecords());
  work();
  observer.takeRecords();
}

function spot() {
  const s = getSelection();
  return s.rangeCount ? [s.anchorNode, s.anchorOffset, s.focusNode, s.focusOffset] : null;
}
function go(at) {
  if (at?.[0]?.isConnected && at[2].isConnected) {
    const size = (n) => (isText(n) ? n.length : n.childNodes.length);
    getSelection().setBaseAndExtent(at[0], Math.min(at[1], size(at[0])), at[2], Math.min(at[3], size(at[2])));
  }
}

let queued = new Set();
function note(records) {
  records = records.filter((r) => !(r.type === "attributes" && (r.attributeName === "style" || r.attributeName === "class") && isLayout(r)));
  if (!records.length) return;
  // The value after: that before the next change of the same, or the one it has.
  const last = new Map();
  const steps = [];
  for (const r of records.reverse()) {
    const key = r.type === "attributes" ? r.attributeName : r.type;
    if (r.type === "childList") {
      steps.unshift({ type: r.type, target: r.target, added: [...r.addedNodes], removed: [...r.removedNodes], next: r.nextSibling, prev: r.previousSibling });
      continue;
    }
    const seen = last.get(r.target) ?? last.set(r.target, {}).get(r.target);
    const now = key in seen ? seen[key] : r.type === "attributes" ? r.target.getAttribute(key) : r.target.data;
    seen[key] = r.oldValue;
    if (now !== r.oldValue) steps.unshift({ type: r.type, target: r.target, name: key, old: r.oldValue, now });
  }
  if (!steps.length) return;
  const typing = steps.every((s) => s.type === "characterData") && steps.length < 4;
  const time = performance.now();
  if (typing && open?.typing && time - open.time < 1200) { open.steps.push(...steps); open.time = time; }
  else if (open?.whole) open.steps.push(...steps);
  else done.push((open = { steps, before, typing, time }));
  open.after = null;
  undone = [];
  touch(steps);
}
/** A paragraph's room and the width of a tab are the layout's; the looks of words are the user's. */
function isLayout(r) {
  if (r.attributeName === "class") return r.target.tagName !== "P" || strip2(r.oldValue) === strip2(r.target.className);
  return r.target.tagName !== "SPAN" || r.target.matches(".t, .d, .o, .f *");
}
const strip2 = (c) => (c ?? "").replace(/ ?\bjj?\b/g, "").trim();

function touch(steps) {
  const each = (n, work) => (up(n, "p") ? work(up(n, "p")) : n.nodeType === 1 && all(n, "p").forEach(work));
  for (const s of steps) {
    // What is not as it was, and what is beside it, whose room may be another.
    if (up(s.target, "p")) changed.add(up(s.target, "p"));
    for (const n of s.added ?? []) each(n, (p) => changed.add(p));
    for (const n of [...(s.added ?? []), ...(s.removed ?? []), s.next, s.prev]) if (n) each(n, (p) => queued.add(p));
    if (up(s.target, "p")) queued.add(up(s.target, "p"));
    else for (const n of blocks(up(s.target, "td, [data-c]") ?? doc).slice(0, 1)) each(n, (p) => queued.add(p));
  }
  if (!touch.asked) {
    touch.asked = true;
    // Before the next picture: letters and their page come together.
    requestAnimationFrame(settle);
  }
}
function settle() {
  touch.asked = false;
  note(observer.takeRecords());
  const now = queued;
  queued = new Set();
  layout(now);
  state();
  // Known at once, so that nothing replaces the page meanwhile; what was typed, when one stops.
  if (!settle.told) { settle.told = true; tell({ k: "typing" }); }
  clearTimeout(settle.later);
  settle.later = setTimeout(send, 150);
}

/** Several changes as one step. */
function act(work) {
  if (act.on) return work();
  act.on = true;
  note(observer.takeRecords());
  const at = spot();
  done.push((open = { steps: [], before: at, whole: true }));
  work();
  // A section and a cell end with a paragraph: Word refuses a file where they do not.
  const cells = all(doc, ".flow td").map((at) => ({ own: blocks(at), at }));
  for (const { own, end, at, next } of [...flows.flatMap(parted), ...cells]) {
    const last = own.at(-1), cell = at.matches("td");
    if (last && last.tagName !== "TABLE") continue;
    if (!cell && !end && (last || blocks(at).length)) continue;
    if (!last && cell && !at.dataset.c && !at.dataset.like) continue;
    const p = make("p", { className: "c" + data.styles[0].class });
    p.dataset.s = data.usual;
    p.append(make("br"));
    if (last) last.after(p); else if (next) next.before(p); else at.prepend(p);
  }
  note(observer.takeRecords());
  if (!open.steps.length) done.pop();
  open = null;
  act.on = false;
}

function step1(from, to, back) {
  note(observer.takeRecords());
  open = null;
  const step = from.pop();
  if (!step) return;
  const at = spot();
  const one = (s) => {
    if (s.type === "childList") {
      const [out, back2] = back ? [s.added, s.removed] : [s.removed, s.added];
      out.forEach((n) => n.remove());
      const next = s.next?.parentNode === s.target ? s.next : s.prev?.parentNode === s.target ? s.prev.nextSibling : s.prev ? null : s.target.firstChild;
      back2.forEach((n) => s.target.insertBefore(n, next));
    } else {
      const value = back ? s.old : s.now;
      if (s.type === "characterData") s.target.data = value;
      else if (value === null) s.target.removeAttribute(s.name); else s.target.setAttribute(s.name, value);
    }
  };
  (back ? [...step.steps].reverse() : step.steps).forEach(one);
  observer.takeRecords();
  touch(step.steps);
  if (back) { step.after = at; go(step.before); } else go(step.after);
  to.push(step);
  reveal();
}
const undo = () => step1(done, undone, true);
const redo = () => step1(undone, done, false);

// ---------------------------------------------------------------------------------------------------------- told to Pier

/** The paragraphs that are not as in the file. */
const changed = new Set();

function value() {
  if (!done.length) { changed.clear(); return null; }
  const out = {};
  const deep = (at) => {
    const own = blocks(at);
    let is = own.some((n) => changed.has(n));
    for (const n of own) for (const c of all(n, "[data-c]")) if (up(c.parentElement, "[data-c]") === at) deep(c);
    is ||= own.length !== kept.get(at)?.length || own.some((n, i) => n !== kept.get(at)[i]) || own.some((n) => n.tagName === "TABLE" && rows(n));
    if (is) out[at.dataset.c] = own.flatMap((n) => block(n));
  };
  // The sections are all in the one body.
  const body = flows[0].dataset.c;
  if (flows.reduce((any, f) => { deep(f); const mine = out[body]; delete out[body]; return any || !!mine; }, false)) {
    out[body] = flows.flatMap(parted).flatMap(({ own, end }) => {
      // A section's paper and columns are in its last paragraph.
      const last = own.at(-1);
      if (!end || own.some((n) => n.dataset.end === end)) return own.flatMap((n) => block(n));
      if (last?.tagName !== "P" || !editable(last)) return [...own.flatMap((n) => block(n)), { end: +end, r: [] }];
      return own.flatMap((n) => block(n, n === last ? end : undefined));
    });
  }
  return JSON.stringify(out);
}
/** The sections of `flow` (those with columns are inside its page): their blocks, the end each had in the file, and where. */
function parted(flow) {
  const out = [];
  let own = [];
  for (const n of flow.children) {
    if (!n.matches(".cols")) { if (!n.matches(".ends")) own.push(n); continue; }
    if (own.length || n.dataset.before) out.push({ own, end: n.dataset.before, at: flow, next: n });
    out.push({ own: blocks(n), end: ended.get(n), at: n });
    own = [];
  }
  return [...out, { own, end: ended.get(flow), at: flow }];
}
const ended = new Map();
const rowsOf = (table) => [...table.rows];
const rows = (table) => rowsOf(table).length !== +table.dataset.rows || rowsOf(table).some((r) => !r.dataset.t);

function block(n, end) {
  if (n.tagName === "TABLE" && rows(n)) {
    const list = rowsOf(n).map((r) => (r.dataset.t ? +r.dataset.t : { like: +r.dataset.like, cells: [...r.cells].filter((c) => c.dataset.like).map((c) => ({ like: +c.dataset.like, blocks: blocks(c).flatMap((n) => block(n)) })) }));
    return list.length ? [{ t: +n.dataset.b, rows: list }] : [];
  }
  // Two halves of one that ended a section: the second does.
  const isEnd = n.dataset.end && all(doc, `[data-end="${n.dataset.end}"]`).at(-1) === n;
  if (n.tagName !== "P" || (n.dataset.b && !changed.has(n) && !end && !n.dataset.end === !isEnd)) return n.dataset.b ? [+n.dataset.b] : [];
  if (n.getAttribute("contenteditable") === "false") return [+n.dataset.b];
  const out = { p: +n.dataset.b || null, r: [] };
  if (n.dataset.ns !== undefined) out.style = n.dataset.ns;
  // From right to left, Word's "left" is where the lines start.
  if (n.dataset.al) out.align = (getComputedStyle(n).direction === "rtl" && { left: "right", right: "left" }[n.dataset.al]) || n.dataset.al;
  if (n.dataset.nl) out.list = n.dataset.nl;
  if (end || isEnd) out.end = +(end ?? n.dataset.end);
  const say = (node, text) => {
    const around = [], own = {};
    let run = null;
    for (let e = node.parentElement; e !== n; e = e.parentElement) {
      if (e.dataset.w) around.unshift(+e.dataset.w);
      run ??= e.dataset.r ? +e.dataset.r : null;
      for (const [k, v] of Object.entries(looks(e))) own[k] ??= v;
    }
    const last = out.r.at(-1);
    const same = last && last.t !== undefined && last.r === run && String(last.w) === String(around) && JSON.stringify(last.o) === JSON.stringify(own);
    if (same) last.t += text; else out.r.push({ r: run, w: around, o: own, t: text });
  };
  const walk = (at) => {
    for (const c of at.childNodes) {
      if (isText(c)) { if (c.data) say(c, c.data); continue; }
      if (c.dataset.x) {
        const run = up(c.parentElement, "[data-r]");
        const around = [];
        for (let e = c.parentElement; e !== n; e = e.parentElement) if (e.dataset.w) around.unshift(+e.dataset.w);
        out.r.push({ r: run && n.contains(run) ? +run.dataset.r : null, w: around, x: c.dataset.x, o: {} });
      } else if (c.matches(".t")) say(c, "\t");
      else if (c.hasAttribute("data-page")) say(c, "\f");
      else if (c.tagName === "BR") { if (c.className === "b") say(c, "\n"); } else walk(c);
    }
  };
  walk(n);
  return [out];
}

/** The looks asked for on words here, by the names Pier knows. */
function looks(e) {
  const s = e.style, out = {};
  if (!s.length) return out;
  if (s.fontWeight) out.b = s.fontWeight === "bold" || +s.fontWeight > 550;
  if (s.fontStyle) out.i = s.fontStyle === "italic";
  if (s.textDecorationLine) { out.u = s.textDecorationLine.includes("underline"); out.s = s.textDecorationLine.includes("line-through"); }
  if (s.fontSize) out.size = s.fontSize.endsWith("pt") ? parseFloat(s.fontSize) : (parseFloat(getComputedStyle(e).fontSize) / PT);
  if (s.color) out.color = hex(s.color);
  if (s.backgroundColor) out.back = hex(s.backgroundColor) ?? "none";
  if (s.fontFamily) out.font = s.fontFamily.split(",")[0].replace(/["']/g, "").trim();
  return out;
}
function hex(color) {
  const n = color.match(/[\d.]+/g);
  if (color.startsWith("#") || !n || n.length < 3 || n[3] === "0") return color.startsWith("#") ? color : undefined;
  return "#" + n.slice(0, 3).map((v) => (+v | 0).toString(16).padStart(2, "0")).join("");
}

let sent = null;
function send() {
  clearTimeout(settle.later);
  if (touch.asked) settle();
  const now = value();
  if (now !== sent || settle.told) tell({ k: "edits", v: (sent = now) });
  settle.told = false;
}

// -------------------------------------------------------------------------------------------------------------- typing

const editable = (p) => p && up(p, ".flow") && !up(p, "[contenteditable=false]");
function paragraphs(range) {
  const root = up(range.commonAncestorContainer, "p") ? [up(range.commonAncestorContainer, "p")] : all(up(range.commonAncestorContainer, "table, .flow, #doc") ?? doc, "p");
  return root.filter((p) => editable(p) && range.intersectsNode(p) && !(range.collapsed && up(range.startContainer, "p") !== p));
}
function current() {
  const s = getSelection();
  return s.rangeCount && up(s.getRangeAt(0).commonAncestorContainer, "#doc") ? s.getRangeAt(0) : null;
}
function caret(node, offset) { getSelection().collapse(node, offset); }
/** An empty paragraph has a line all the same, with the looks of its last words. */
function fill(p) {
  if (p.textContent || p.querySelector("br, img, .t, .f, .d")) return;
  const run = [...p.children].find((n) => n.tagName === "SPAN" && !n.dataset.x && !n.hidden);
  (run ?? p).append(make("br"));
}
/** Nobody sees it: it holds the caret where there is no letter. */
const HOLD = "\ufeff";
const isEmpty = (p) => !p.textContent.replaceAll(HOLD, "") && !p.querySelector("img, .t, .f, .d, br.b");
function start(p) {
  const walk = document.createTreeWalker(p, NodeFilter.SHOW_TEXT, (n) => (up(n, "[data-x], .t") ? 2 : 1));
  const text = walk.nextNode();
  if (text) return caret(text, 0);
  const br = p.querySelector("br");
  if (br) caret(br.parentNode, [...br.parentNode.childNodes].indexOf(br)); else caret(p, 0);
}

/** Takes the words of `range` out; what is left of its first and last paragraphs comes together. */
function cut(range) {
  const list = paragraphs(range);
  const [first, last] = [list[0], list.at(-1)];
  if (!first) return;
  const [from, to] = [range.cloneRange(), range.cloneRange()];
  if (first === last) {
    if (!first.contains(from.startContainer)) from.setStart(first, 0);
    if (!first.contains(from.endContainer)) from.setEnd(first, first.childNodes.length);
    empty(from);
  } else {
    const same = up(first.parentElement, "[data-c], td") === up(last.parentElement, "[data-c], td");
    if (first.contains(from.startContainer)) { from.setEnd(first, first.childNodes.length); empty(from); }
    if (last.contains(to.endContainer)) { to.setStart(last, 0); empty(to); }
    const between = new Range();
    between.setStartAfter(first);
    between.setEndBefore(last);
    for (const table of all(doc, ".flow table")) if (table.isConnected && between.intersectsNode(table) && !table.contains(first) && !table.contains(last)) table.remove();
    for (const p of list.slice(1, -1)) {
      if (!p.isConnected) continue;
      const cell = up(p, "td");
      if (cell && !cell.contains(first) && !cell.contains(last) && cell.querySelector("p") === p) { p.replaceChildren(); fill(p); } else p.remove();
    }
    for (const p of all(doc, ".flow p[contenteditable=false]")) if (between.intersectsNode(p) && range.comparePoint(p, 0) === 0) drop(p);
    if (same) {
      first.append(...last.childNodes);
      last.remove();
    } else fill(last);
  }
  fill(first);
  if (!first.contains(getSelection().anchorNode) || !getSelection().isCollapsed) from.startContainer.isConnected && first.contains(from.startContainer) ? caret(from.startContainer, from.startOffset) : start(first);
}
/** A paragraph that is not typed in, with those of the same table of contents. */
const drop = (p) => (p.dataset.g ? all(doc, `[data-g="${p.dataset.g}"]`) : [p]).forEach((n) => n.remove());
/** Deletes, and the runs left with nothing. */
function empty(range) {
  const p = up(range.commonAncestorContainer, "p");
  const [node, offset] = [range.startContainer, range.startOffset];
  range.deleteContents();
  for (const n of all(p, "span[data-r], span[style]")) if (!n.childNodes.length && !n.contains(node) && !n.matches(".t, [data-x], [data-x] *")) n.remove();
  for (const n of p.childNodes) if (isText(n) && !n.data && n !== node) n.remove();
  range.setStart(node, Math.min(offset, isText(node) ? node.length : node.childNodes.length));
  range.collapse(true);
}

/** Two paragraphs from one, where the caret is. */
function split() {
  let range = current();
  if (!range.collapsed) { cut(range); range = current(); }
  const p = up(range.startContainer, "p");
  if (!editable(p)) return;
  if (isEmpty(p) && p.dataset.n) return enlist(p, null);
  const rest = range.cloneRange();
  rest.setEnd(p, p.childNodes.length);
  const words = rest.cloneContents();
  const atEnd = !words.textContent && !words.querySelector?.("img, .f, .t, .d, br.b");
  const next = p.cloneNode(false);
  ["label"].forEach((n) => delete next.dataset[n]);
  if (atEnd) {
    const from = up(range.startContainer, "span[data-r], span[style]");
    const run = from && p.contains(from) && !from.dataset.x ? from.cloneNode(false) : null;
    const style = data.styles.find((s) => s.id === (p.dataset.ns ?? p.dataset.s));
    const after = style?.next && style.next !== style.id && data.styles.find((s) => s.id === style.next);
    if (after) { restyle(next, after); next.append(make("br")); } else { run?.append(make("br")); next.append(run ?? make("br")); }
    if (p.lastChild?.nodeName === "BR" && !p.lastChild.className && !isEmpty(p)) p.lastChild.remove();
  } else {
    // Each piece is in the page before its words go in it: undoing knows only of what moves there.
    let at = rest.startContainer;
    if (isText(at)) { if (rest.startOffset) at = at.splitText(rest.startOffset); } else at = at.childNodes[rest.startOffset] ?? at.appendChild(document.createTextNode(""));
    while (at.parentNode !== p) {
      const piece = at.parentNode.cloneNode(false);
      at.parentNode.after(piece);
      while (at) { const more = at.nextSibling; piece.append(at); at = more; }
      at = piece;
    }
    p.after(next);
    while (at) { const more = at.nextSibling; next.append(at); at = more; }
    for (const n of [...all(p, "span[data-r], span[style], a"), ...all(next, "span[data-r], span[style], a")]) if (!n.textContent && !n.firstElementChild && !n.matches(".t, [data-x], [data-x] *")) n.remove();
    fill(p); fill(next);
  }
  if (atEnd) p.after(next);
  start(next);
}

function insert(text) {
  const range = current();
  if (!range.collapsed) { cut(range); }
  const lines = text.replace(/\r\n?/g, "\n").split("\n");
  if (lines.length > 1 && lines.at(-1) === "") lines.pop();
  const type = (line) => line.split("\t").forEach((part, k) => { if (k) put(tab()); if (part) word(part); });
  type(lines[0]);
  if (lines.length < 2) return;
  split();
  // Those between come all at once: the page is laid out each time the caret moves.
  const at = current().startContainer, next = up(at, "p"), run = up(at, "span[data-r], span[style]");
  next.before(...lines.slice(1, -1).map((line) => {
    const p = next.cloneNode(false), to = run && next.contains(run) && !run.dataset.x ? p.appendChild(run.cloneNode(false)) : p;
    line.split("\t").forEach((part, k) => { if (k) to.append(tab()); if (part) to.append(part); });
    fill(p);
    return p;
  }));
  type(lines.at(-1));
}
const tab = () => { const t = make("span", { className: "t", textContent: "\t" }); t.contentEditable = "false"; return t; };
function word(text) {
  const range = current(), at = range.startContainer;
  if (isText(at) && editable(at)) {
    const from = range.startOffset;
    at.insertData(from, text);
    return caret(at, from + text.length);
  }
  put(document.createTextNode(text));
}
/** `node` where the caret is, which goes after it. */
function put(node) {
  const range = current(), p = up(range.startContainer, "p");
  if (!p) return;
  const br = [...p.querySelectorAll("br")].find((b) => !b.className);
  range.insertNode(node);
  if (br && (isText(node) || node.nodeName !== "BR")) br.remove();
  if (isText(node)) caret(node, node.length); else {
    const at = node.parentNode;
    let next = node.nextSibling;
    if (!next || !isText(next)) { next = document.createTextNode(""); node.after(next); }
    caret(next, 0);
    if (at.isConnected && !next.data && node.nodeName === "BR" && !after2(p, next)) p.append(make("br"));
  }
}
const after2 = (p, node) => { const r = new Range(); r.setStartAfter(node); r.setEnd(p, p.childNodes.length); const c = r.cloneContents(); return c.textContent || c.querySelector?.("br, img, .t"); };

doc.addEventListener("beforeinput", (e) => {
  const range = current();
  if (!range || !editable(range.startContainer)) return e.preventDefault();
  if (!open?.typing) before = spot(); else if (performance.now() - open.time > 1200) before = spot();
  const kind = e.inputType;
  if (kind === "insertCompositionText" || kind === "deleteCompositionText" || kind === "insertFromComposition") return;
  const mine = (work) => { e.preventDefault(); act(work); reveal(); };
  const text = e.data ?? pasted(e.dataTransfer);
  if (kind === "insertText" || kind === "insertReplacementText") {
    // The browser types a letter; between two paragraphs, or in none, this does.
    const own = isText(range.startContainer) && !up(range.startContainer, "[data-x], .t");
    if (!range.collapsed || !own) mine(() => insert(text));
    return;
  }
  if (kind === "insertParagraph") return mine(split);
  if (kind === "insertLineBreak") return mine(() => { if (!current().collapsed) cut(current()); put(make("br", { className: "b" })); });
  if (kind === "insertFromPaste" || kind === "insertFromDrop" || kind === "insertFromYank") return mine(() => insert(text));
  if (kind === "historyUndo") { e.preventDefault(); return undo(); }
  if (kind === "historyRedo") { e.preventDefault(); return redo(); }
  if (kind.startsWith("delete")) {
    if (!range.collapsed) return mine(() => cut(current()));
    const p = up(range.startContainer, "p"), back = kind.includes("Backward");
    const target = e.getTargetRanges()[0];
    const to = target && Object.assign(new Range(), {});
    if (target) { to.setStart(target.startContainer, target.startOffset); to.setEnd(target.endContainer, target.endOffset); }
    const inside = target && p.contains(to.startContainer) && p.contains(to.endContainer) && !to.collapsed;
    if (inside) {
      // One letter among others: the browser does it. The last of its run, a picture, a field: this.
      const node = to.startContainer;
      if (isText(node) && node === to.endContainer && node.length > to.endOffset - to.startOffset && editable(node)) return;
      return mine(() => { cut(to); });
    }
    return mine(() => {
      if (back && p.dataset.n) return enlist(p, null);
      const next = back ? beside(p, -1) : beside(p, 1);
      if (!next) return;
      const [a, b] = back ? [next, p] : [p, next];
      // Next to a table: only an empty paragraph goes.
      if (a.parentNode !== b.parentNode || a.tagName !== "P" || b.tagName !== "P" || !editable(a) || !editable(b)) {
        const other = back ? a : b;
        if (isEmpty(p) && blocks(p.parentElement).filter((n) => n.tagName === "P").length > 1) { p.remove(); start(other.tagName === "P" ? other : other.querySelector("p") ?? other); }
        else if (other.getAttribute?.("contenteditable") === "false" && other.tagName === "P") drop(other);
        return;
      }
      if (isEmpty(a)) { const keep = b; a.remove(); return start(keep); }
      const join = new Range();
      join.selectNodeContents(a);
      join.collapse(false);
      join.setEnd(b, 0);
      const end = [...document.createRange().createContextualFragment ? [a.lastChild] : []][0];
      for (const br of all(a, "br:not(.b)")) br.remove();
      if (isEmpty(b)) b.replaceChildren();
      const offset = a.childNodes.length;
      a.append(...b.childNodes);
      b.remove();
      const text = lastText(end);
      if (text) caret(text, text.length); else caret(a, offset);
    });
  }
  if (kind.startsWith("format")) {
    e.preventDefault();
    const what = { formatBold: "b", formatItalic: "i", formatUnderline: "u" }[kind];
    if (what) toggle(what);
    return;
  }
  e.preventDefault();
});
/** What was copied, a line for each paragraph: as plain text, the browser puts an empty line between two. */
// shortcut: words alone, in the looks of the place they go to; keep bold and the like if asked.
function pasted(from) {
  const [html, plain] = [from?.getData("text/html") ?? "", from?.getData("text/plain") ?? ""];
  if (!/<(p|li|h[1-6])[\s>]/i.test(html)) return plain;
  return lines(new DOMParser().parseFromString(html, "text/html").body).join("\n").replaceAll(HOLD, "") || plain;
}
const BLOCK = /^(p|li|ul|ol|dl|dt|dd|div|pre|blockquote|table|caption|tr|h[1-6]|hr|section|article|header|footer|main|aside|nav|figure|figcaption|address|details|summary|form|fieldset)$/i;
/** The lines of `at`, of another page. */
function lines(at) {
  const out = [""];
  const end = () => { if (/[^ ]/.test(out.at(-1))) out.push(""); else out[out.length - 1] = ""; };
  const walk = (at) => {
    for (const n of at.childNodes) {
      if (isText(n)) {
        const had = out.pop();
        // Tabs and spaces that show there, as in another part of this document.
        if (n.parentElement.closest("[style*=white-space]")?.style.whiteSpace.startsWith("pre")) { out.push(had + n.data.replace(/[\r\n]+/g, " ")); continue; }
        const text = n.data.replace(/[ \t\r\n]+/g, " ");
        out.push(had + (!had || had.endsWith(" ") ? text.replace(/^ /, "") : text));
        continue;
      }
      if (n.nodeType !== 1 || /^(style|script|title|template)$/i.test(n.tagName)) continue;
      if (n.tagName === "BR") { end(); continue; }
      const tabs = /mso-tab-count:\s*(\d)/.exec(n.getAttribute("style"));
      if (tabs) { out.push(out.pop() + "\t".repeat(+tabs[1])); continue; }
      if (!BLOCK.test(n.tagName)) { walk(n); continue; }
      end();
      if (n.tagName === "PRE") out.splice(-1, 1, ...n.textContent.replace(/\n$/, "").split("\n"), "");
      // A table that only lays a page out is not one.
      else if (n.tagName === "TR" && !n.querySelector("table")) out.splice(-1, 1, [...n.cells].map((c) => lines(c).join(" ")).join("\t"), "");
      // An empty line: a paragraph with nothing at all has no height.
      else if (n.tagName === "P" && !n.textContent && n.querySelector("br")) out.splice(-1, 1, "", "");
      else walk(n);
      end();
    }
  };
  walk(at);
  return out.map((l) => l.replace(/ $/, "")).filter((l, i) => l || (i && i < out.length - 1));
}
const lastText = (node) => { if (!node?.isConnected) return null; if (isText(node)) return node; if (node.dataset?.x || node.matches?.(".t")) return null; for (const c of [...node.childNodes].reverse()) { const t = lastText(c); if (t) return t; } return null; };
function beside(p, way) {
  let n = way < 0 ? p.previousElementSibling : p.nextElementSibling;
  while (n && (n.hidden || n.classList.contains("ends"))) n = way < 0 ? n.previousElementSibling : n.nextElementSibling;
  return n;
}
/** The caret in sight. */
function reveal() {
  const range = current();
  if (!range) return;
  let r = range.getClientRects()[0];
  if (!r) r = up(range.startContainer, "p, span")?.getBoundingClientRect();
  const box = desk.getBoundingClientRect();
  if (!r) return;
  if (r.bottom > box.bottom - 20) desk.scrollTop += r.bottom - box.bottom + 60;
  else if (r.top < box.top + 10) desk.scrollTop -= box.top - r.top + 60;
}

// --------------------------------------------------------------------------------------------------------------- the looks

/** The words of the selection, each in a run of its own. */
function runs(range) {
  const out = [];
  for (const p of paragraphs(range)) {
    const walk = document.createTreeWalker(p, NodeFilter.SHOW_TEXT, (n) => (up(n, "[data-x], .t") ? 2 : 1));
    const texts = [];
    while (walk.nextNode()) texts.push(walk.currentNode);
    for (let t of texts) {
      if (!range.intersectsNode(t) || !t.length) continue;
      const from = t === range.startContainer ? range.startOffset : 0, to = t === range.endContainer ? range.endOffset : t.length;
      if (to <= from) continue;
      if (to < t.length) t.splitText(to);
      if (from > 0) t = t.splitText(from);
      out.push(alone(t, p));
    }
  }
  return out;
}
function alone(text, p) {
  let run = up(text, "span");
  if (!run || !p.contains(run) || run.dataset.w || run.contains(p)) {
    run = make("span");
    text.replaceWith(run);
    run.append(text);
    return run;
  }
  if (run.childNodes.length > 1) {
    if (text.previousSibling) {
      const head = run.cloneNode(false);
      run.before(head);
      while (run.firstChild !== text) head.append(run.firstChild);
    }
    if (text.nextSibling) {
      const tail = run.cloneNode(false);
      run.after(tail);
      while (run.lastChild !== text) tail.prepend(run.lastChild);
    }
  }
  return run;
}

/** The looks at the caret. */
function here() {
  const range = current();
  if (!range) return null;
  let at = range.startContainer;
  if (!isText(at)) at = at.childNodes[range.startOffset] ?? at;
  // A selection that starts at the end of a run has the looks of the next.
  if (isText(at) && !range.collapsed && range.startOffset === at.length) {
    const walk = document.createTreeWalker(doc, NodeFilter.SHOW_TEXT);
    walk.currentNode = at;
    at = walk.nextNode() ?? at;
  }
  const e = isText(at) ? at.parentElement : at.nodeType === 1 ? at : at.parentElement;
  const p = up(e, "p");
  if (!p || !up(p, ".flow")) return null;
  const css = getComputedStyle(e);
  let line = "";
  for (let n = e; n && n !== p.parentElement; n = n.parentElement) {
    const own = getComputedStyle(n).textDecorationLine;
    if (own !== "none") line += own;
    if (n.style?.textDecorationLine === "none") break;
  }
  return { p, css, b: +css.fontWeight > 550, i: css.fontStyle === "italic", u: line.includes("underline"), s: line.includes("line-through"),
    size: Math.round((parseFloat(css.fontSize) / PT) * 2) / 2, font: css.fontFamily.split(",")[0].replace(/["']/g, ""), color: css.color, back: css.backgroundColor };
}

function format(change) {
  const range = current();
  if (!range || !paragraphs(range).length) return;
  act(() => {
    if (range.collapsed) {
      // For the letters to come.
      const p = up(range.startContainer, "p"), hold = document.createTextNode(HOLD);
      range.insertNode(hold);
      const run = alone(hold, p);
      change(run);
      caret(hold, 1);
      return;
    }
    const list = runs(range);
    list.forEach(change);
    if (list.length) getSelection().setBaseAndExtent(list[0].firstChild, 0, list.at(-1).lastChild, list.at(-1).lastChild.length);
  });
  back();
}
const back = () => doc.focus({ preventScroll: true });
function toggle(what) {
  const now = here();
  if (!now) return;
  const on = !now[what];
  format((run) => {
    if (what === "b") run.style.fontWeight = on ? "bold" : "normal";
    if (what === "i") run.style.fontStyle = on ? "italic" : "normal";
    if (what === "u" || what === "s") {
      const line = getComputedStyle(run).textDecorationLine;
      const has = { u: line.includes("underline"), s: line.includes("line-through"), [what]: on };
      run.style.textDecorationLine = [has.u && "underline", has.s && "line-through"].filter(Boolean).join(" ") || "none";
    }
  });
}
const eachParagraph = (work) => { const range = current(); if (range) act(() => paragraphs(range).forEach(work)); back(); };
// shortcut: in a cell, without what the table's style adds until the file is read again; give the cells their looks if asked.
function restyle(p, style) {
  p.className = [`c${style.class}`, ...[...p.classList].filter((c) => /^(l|on|l\d+_\d)$/.test(c))].join(" ");
  // Its list says where it goes in, not its new style.
  if (p.dataset.n) p.classList.add("on");
  p.dataset.ns = p.dataset.s = style.id;
  delete p.dataset.al;
}
/** In a list, at its first level or that `level`; or in none. */
function enlist(p, id, level = 0) {
  [...p.classList].filter((c) => /^(l|on|un|l\d+_\d)$/.test(c)).forEach((c) => p.classList.remove(c));
  delete p.dataset.label;
  if (id === null) {
    p.classList.add("un");
    delete p.dataset.n;
    p.dataset.nl = "0:0";
    return;
  }
  p.classList.add("l", "on", `l${id}_${level}`);
  p.dataset.n = p.dataset.nl = `${id}:${level}`;
}
const listOf = (bullets) => Object.keys(data.lists).filter((id) => /^\d+$/.test(id) && (data.lists[id].levels[0][1] === "bullet") === bullets && data.lists[id].levels[0][2]).at(bullets ? 0 : -1);
function list(bullets) {
  const id = listOf(bullets), now = here();
  if (!id || !now) return;
  const has = now.p.dataset.n && (data.lists[now.p.dataset.n.split(":")[0]]?.levels[0][1] === "bullet") === bullets;
  eachParagraph((p) => enlist(p, has ? null : id, 0));
}

// ---------------------------------------------------------------------------------------------------------------- tables

function row(way) {
  const tr = up(current()?.startContainer, ".flow tr");
  if (!tr) return;
  act(() => {
    if (way === "table") {
      const table = up(tr, "table"), next = beside(table, 1) ?? beside(table, -1);
      table.remove();
      return next && start(next.tagName === "P" ? next : next.querySelector("p") ?? next);
    }
    if (way === "gone") {
      const next = tr.nextElementSibling ?? tr.previousElementSibling;
      if (!next) return row("table");
      tr.remove();
      return start(next.querySelector("p"));
    }
    const fresh = tr.cloneNode(false);
    fresh.dataset.like = tr.dataset.t ?? tr.dataset.like;
    delete fresh.dataset.t;
    for (const cell of tr.cells) {
      const c = cell.cloneNode(false);
      fresh.append(c);
      // The room before a row that starts further is no cell.
      if (!cell.dataset.c && !cell.dataset.like) continue;
      c.dataset.like = cell.dataset.c ?? cell.dataset.like;
      delete c.dataset.c;
      const p = [...cell.children].find((n) => n.tagName === "P")?.cloneNode(false) ?? make("p");
      const run = cell.querySelector("p > span[data-r]:not([data-x])")?.cloneNode(false);
      run?.append(make("br"));
      p.append(run ?? make("br"));
      c.append(p);
    }
    if (way === "above") tr.before(fresh); else tr.after(fresh);
    start(fresh.querySelector("p"));
  });
  back();
}

// ----------------------------------------------------------------------------------------------------------------- the bar

const icon = (d) => `<svg viewBox="0 0 16 16"><path d="${d}"/></svg>`;
const line = (rows) => icon(rows.map(([a, b], i) => `M${a} ${3.5 + i * 3}H${b}`).join(""));
const BAR = [
  ["style", "pick style", "Style", "", () => menu("style", data.styles.map((s) => [s.name[0].toUpperCase() + s.name.slice(1), () => eachParagraph((p) => restyle(p, s)), here()?.p.dataset.s === s.id]))],
  ["font", "pick font w2", "Font", "", () => menu("font", fonts().map((f) => [f, () => format((r) => (r.style.fontFamily = `"${f}"`)), here()?.font === f, `font-family:"${f}"`]))],
  ["size", "pick size", "Size", "", () => menu("size", [8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 36, 48, 72].map((n) => [String(n), () => format((r) => (r.style.fontSize = n + "pt")), here()?.size === n]))],
  [],
  ["b", "", "Bold (Ctrl+B)", "<b>B</b>", () => toggle("b")],
  ["i", "", "Italic (Ctrl+I)", "<em style='font-family:Georgia,serif'>I</em>", () => toggle("i")],
  ["u", "", "Underline (Ctrl+U)", "<u>U</u>", () => toggle("u")],
  ["s", "w1", "Strikethrough", "<s>S</s>", () => toggle("s")],
  ["color", "", "Text colour", "<span id='ink' style='border-bottom:2.5px solid;line-height:14px;padding:0 1px'>A</span>", () => palette("color", "color", "Automatic", "#000000")],
  ["back", "w1", "Highlight", icon("M3 13h10M5 10l5.5-6.500 2.500 2-5.500 6.500H5z"), () => palette("back", "backgroundColor", "None", "transparent")],
  ["", "w1"],
  ["left", "w1", "Align left", line([[2, 14], [2, 10], [2, 14], [2, 9]]), () => align("left")],
  ["center", "w1", "Centre", line([[2, 14], [4, 12], [2, 14], [5, 11]]), () => align("center")],
  ["right", "w1", "Align right", line([[2, 14], [6, 14], [2, 14], [7, 14]]), () => align("right")],
  ["justify", "w3", "Justify", line([[2, 14], [2, 14], [2, 14], [2, 14]]), () => align("justify")],
  ["bullets", "w2", "Bullets", icon("M6 4h8M6 8h8M6 12h8M2.500 4h.01M2.500 8h.01M2.500 12h.01"), () => list(true)],
  ["numbers", "w2", "Numbers", icon("M7 4h7M7 8h7M7 12h7M2 3l1-.5V6M2 9.500h1.800L2 12.500h2"), () => list(false)],
  ["table", "", "Rows", icon("M2 3h12v10H2zM2 6.500h12M2 10h12M7 3v10"), () => menu("table", tableMenu())],
  ["", "grow"],
  ["undo", "", "Undo (Ctrl+Z)", icon("M6 4L3 7l3 3M3 7h6.500a3 3 0 0 1 0 6H7"), undo],
  ["redo", "", "Redo (Ctrl+Y)", icon("M10 4l3 3-3 3M13 7H6.500a3 3 0 0 0 0 6H9"), redo],
  ["zoom", "w1", "Zoom", "", () => menu("zoom", [["Fit width", () => zoom(null), wanted === null], ...[50, 75, 100, 125, 150, 200].map((n) => [n + " %", () => zoom(n / 100), wanted === n / 100])])],
];
const buttons = {};
for (const [name, kind, title, html, act] of BAR) {
  if (!act) { bar.append(kind?.includes("grow") ? make("span", { className: "grow" }) : make("i", { className: kind ?? "" })); continue; }
  const b = make("button", { className: kind, title, innerHTML: html, type: "button" });
  b.setAttribute("aria-label", title);
  // The words stay selected.
  b.addEventListener("mousedown", (e) => e.preventDefault());
  b.addEventListener("click", act);
  if (kind.includes("pick") || name === "zoom") b.innerHTML = "<span></span>";
  buttons[name] = b;
  bar.append(b);
}
if (data.styles.length < 2) buttons.style.remove();
if (!listOf(true)) buttons.bullets.remove();
if (!listOf(false)) buttons.numbers.remove();
function show(name, text) { const s = buttons[name].firstChild; if (s.textContent !== text) s.textContent = text; }
const fonts = () => [...new Set([...data.fonts.map((f) => f.split("'")[1]), "Arial", "Calibri", "Cambria", "Consolas", "Georgia", "Segoe UI", "Times New Roman", "Verdana"])].sort();
const align = (how) => eachParagraph((p) => (p.dataset.al = how));

function tableMenu() {
  const table = up(current()?.startContainer, "table");
  const whole = ["Delete table", () => row("table")];
  // A cell over several rows: one of them does not go alone.
  if (!table || table.querySelector("td[rowspan]")) return [whole];
  return [["Row above", () => row("above")], ["Row below", () => row("below")], ["Delete row", () => row("gone")], whole];
}

function state() {
  const now = here();
  const range = current();
  for (const [name, b] of Object.entries(buttons)) if (!["undo", "redo", "zoom"].includes(name)) b.disabled = !now || !editable(now.p);
  buttons.undo.disabled = !done.length;
  buttons.redo.disabled = !undone.length;
  buttons.table.hidden = !(range && up(range.startContainer, ".flow table"));
  if (!now) {
    if (!buttons.style.textContent) { show("style", "Style"); show("font", "Font"); show("size", "Size"); }
    return;
  }
  const style = data.styles.find((s) => s.id === now.p.dataset.s);
  show("style", style ? style.name[0].toUpperCase() + style.name.slice(1) : now.p.dataset.s || "Normal");
  show("font", now.font);
  show("size", String(now.size));
  for (const n of ["b", "i", "u", "s"]) buttons[n].classList.toggle("on", now[n]);
  const { textAlign, direction } = getComputedStyle(now.p);
  const how = { start: direction === "rtl" ? "right" : "left", end: direction === "rtl" ? "left" : "right" }[textAlign] ?? textAlign;
  for (const n of ["left", "center", "right", "justify"]) buttons[n].classList.toggle("on", n === how);
  const list = now.p.dataset.n && data.lists[now.p.dataset.n.split(":")[0]]?.levels[+now.p.dataset.n.split(":")[1]][1];
  buttons.bullets.classList.toggle("on", list === "bullet");
  buttons.numbers.classList.toggle("on", !!list && list !== "bullet");
  $("ink").style.borderColor = now.color;
}

let shown = null;
function close() { shown?.remove(); shown = null; }
function float(name, node) {
  const again = shown?.dataset.of === name;
  close();
  if (again) return;
  node.dataset.of = name;
  node.addEventListener("mousedown", (e) => e.preventDefault());
  document.body.append(node);
  const at = buttons[name].getBoundingClientRect();
  node.style.top = at.bottom + 4 + "px";
  node.style.left = Math.max(4, Math.min(at.left, innerWidth - node.offsetWidth - 4)) + "px";
  shown = node;
  node.querySelector(".on")?.scrollIntoView({ block: "center" });
}
function menu(name, items) {
  const node = make("div", { className: "menu" });
  for (const [text, act, on, css] of items) {
    const b = make("button", { textContent: text, className: on ? "on" : "", type: "button" });
    if (css) b.style.cssText = css;
    b.addEventListener("click", () => { close(); act(); });
    node.append(b);
  }
  float(name, node);
}
function palette(name, css, none, value) {
  const node = make("div", { className: "menu colors" });
  const set = (v) => () => { close(); format((r) => (r.style[css] = v)); };
  const first = make("button", { textContent: none, className: "wide", type: "button" });
  first.addEventListener("click", set(value));
  node.append(first);
  const inks = ["#000000", "#5f6b78", "#1f4e79", "#2f6f4f", "#8a5a00", "#a03030", "#7f7f7f", "#a6a6a6", "#2e75b6", "#4ea72e", "#c55a11", "#c00000", "#6f42a0", "#b83280", "#0f7c8a", "#3a5fcd", "#d99a00", "#e04b4b"];
  const backs = ["#ffff00", "#fff2b3", "#d9f2d0", "#cfe8ff", "#ffd9d9", "#ecdcf7", "#ffe0b8", "#d5f5f0", "#e6e6e6", "#00ff00", "#00ffff", "#ff80c0"];
  for (const c of css === "color" ? inks : backs) {
    const b = make("button", { title: c, type: "button" });
    b.style.background = c;
    b.addEventListener("click", set(c));
    node.append(b);
  }
  float(name, node);
}
addEventListener("mousedown", (e) => { if (shown && !shown.contains(e.target) && !bar.contains(e.target)) close(); });
addEventListener("blur", close);

function zoom(to) { wanted = to === null ? null : Math.min(4, Math.max(0.25, to)); sessionStorage.zoom = wanted ?? ""; quiet(fit); }

// ---------------------------------------------------------------------------------------------------------------- the keys

addEventListener("keydown", (e) => {
  const key = e.key.toLowerCase(), ctrl = (e.ctrlKey || e.metaKey) && !e.altKey;
  const mine = (work) => { e.preventDefault(); e.stopPropagation(); work?.(); };
  if (key === "escape") return mine(() => { if (shown) return close(); send(); tell({ k: "escape" }); });
  // Pier's own: tabs, search, settings, and the answers to Pi's questions.
  if (ctrl ? ["w", "t", "k", ",", "tab"].includes(key) || /^Digit[1-9]$/.test(e.code) : e.altKey && !e.ctrlKey && ["y", "a", "n"].includes(key)) {
    return mine(() => { send(); tell({ k: "key", key: ctrl && e.code.startsWith("Digit") ? e.code.slice(5) : e.key, alt: e.altKey, shift: e.shiftKey }); });
  }
  if (ctrl) {
    if (key === "s") return mine(() => { send(); tell({ k: "save" }); });
    if (key === "z") return mine(e.shiftKey ? redo : undo);
    if (key === "y") return mine(redo);
    if (key === "b" || key === "i" || key === "u") return mine(() => toggle(key));
    if (key === "enter") return mine(() => editable(current()?.startContainer) && act(() => { split(); const p = up(current().startContainer, "p"); if (editable(p?.previousElementSibling)) { const mark = make("span"); mark.setAttribute("data-page", ""); mark.contentEditable = "false"; p.previousElementSibling.append(mark); } }));
    if (key === "=" || key === "+") return mine(() => zoom(scale * 1.1));
    if (key === "-") return mine(() => zoom(scale / 1.1));
    if (key === "0") return mine(() => zoom(null));
    // The browser's own: reload, print, its source.
    if (["r", "p", "j", "g", "o", "n", "t", "w", "h", "d", "e", "k", "l"].includes(key) || (e.shiftKey && ["c", "j"].includes(key))) return mine();
  }
  if (/^f([1-9]|1[0-2])$/.test(key) && key !== "f3") return mine();
  if (key === "tab" && !ctrl) {
    const range = current(), p = range && up(range.startContainer, "p");
    if (!p || !editable(p)) return;
    const cell = up(p, "td");
    if (cell) return mine(() => {
      const cells = [...up(cell, "table").querySelectorAll("td")].filter((c) => c.querySelector("p") && up(c, "table") === up(cell, "table"));
      const next = cells[cells.indexOf(cell) + (e.shiftKey ? -1 : 1)];
      if (next) { start(next.querySelector("p")); reveal(); } else if (!e.shiftKey && !up(cell, "table").querySelector("td[rowspan]")) row("below");
    });
    if (p.dataset.n) {
      const at = new Range();
      at.setStart(p, 0); at.setEnd(range.startContainer, range.startOffset);
      if (!at.toString()) {
        const [id, level] = p.dataset.n.split(":");
        return mine(() => eachParagraph((q) => q.dataset.n && enlist(q, id, Math.min(8, Math.max(0, +level + (e.shiftKey ? -1 : 1))))));
      }
    }
    if (!e.shiftKey) mine(() => act(() => { if (!current().collapsed) cut(current()); put(tab()); }));
  }
}, true);
addEventListener("wheel", (e) => { if (e.ctrlKey) { e.preventDefault(); zoom(scale * Math.exp(-e.deltaY / 500)); } }, { passive: false });
// Elsewhere its menu would load the page again, without what was typed.
addEventListener("contextmenu", (e) => { if (!editable(e.target)) e.preventDefault(); });
doc.addEventListener("click", (e) => {
  const link = up(e.target, "a[data-to]");
  if (link && (e.ctrlKey || e.metaKey)) { e.preventDefault(); tell({ k: "link", to: link.dataset.to }); }
});
doc.addEventListener("dragstart", (e) => { if (e.target.nodeType === 1) e.preventDefault(); });
document.addEventListener("selectionchange", () => { if (!state.asked) { state.asked = true; requestAnimationFrame(() => { state.asked = false; if (!touch.asked) state(); }); } });
let wait = 0;
desk.addEventListener("scroll", () => { clearTimeout(wait); wait = setTimeout(() => (sessionStorage.at = desk.scrollTop / scale), 120); }, { passive: true });
new ResizeObserver(() => quiet(fit)).observe(desk);

// --------------------------------------------------------------------------------------------------------------- the start

if (sessionStorage.zoom) wanted = +sessionStorage.zoom;
ends();
for (const t of all(doc, ".flow table")) t.dataset.rows = t.rows.length;
/** The blocks of each place, and the last paragraph of each section, as in the file. */
const kept = new Map(all(doc, "[data-c]").map((c) => [c, blocks(c)]));
for (const f of flows) {
  for (const { own, at, next } of parted(f)) {
    const end = own.findLast((n) => n.dataset.end)?.dataset.end;
    if (next) next.dataset.before = end ?? ""; else if (at !== flows.at(-1)) ended.set(at, end);
  }
}
layout();
if (sessionStorage.at) desk.scrollTop = sessionStorage.at * scale;
flows.forEach((f) => observer.observe(f, WATCH));
state();
document.fonts?.ready.then(() => quiet(() => { sheets(); fit(); }));
window.pier = { colors, save: () => { send(); tell({ k: "save" }); } };

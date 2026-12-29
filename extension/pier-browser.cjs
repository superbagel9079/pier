// Pi's hands in Pier's browser. This file has two parts, run by the same Node:
// - started by Pi (`npx -p @playwright/mcp@… node pier-browser.cjs`), it stands before Playwright's MCP server: it adds
//   one tool, `browser_steps`, several gestures in one call, and gives Pi the page in short;
// - loaded by that server for each page (`PLAYWRIGHT_MCP_INIT_PAGE`), it draws Pi's own pointer, which goes to each
//   thing before Pi touches it. Drawing never stops a gesture: whatever fails there is left.

const { spawn } = require("node:child_process");
const { existsSync } = require("node:fs");
const { join, dirname } = require("node:path");

// ------------------------------------------------------------------------------------------------- the pointer

// A page that does not answer (a dialog open, a script at work) does not hold Pi longer than this.
const DRAW_MS = 2200;
const dressed = Symbol.for("pier.dressed");
// Where the pointer was, by page: it goes on from there in the next document.
const last = new WeakMap();

const within = (work) => Promise.race([work.catch(() => {}), new Promise((done) => setTimeout(done, DRAW_MS).unref?.())]);

/** Whether things stay still: as Pier's own setting for animations says; else null, as Windows' does. */
const isStill = () =>
	fetch(`${process.env.PLAYWRIGHT_MCP_CDP_ENDPOINT}/pier/moves`, { signal: AbortSignal.timeout(500) }).then(async (r) => ({ yes: false, no: true })[await r.text()] ?? null, () => null);

/** The pointer goes to `locator`, then does as `kind` says. */
const show = (locator, kind) =>
	within(
		(async () => {
			const page = locator.page();
			const still = await isStill();
			await locator.evaluate(reach, still, { timeout: DRAW_MS });
			const box = await locator.boundingBox({ timeout: DRAW_MS });
			if (box) last.set(page, await page.evaluate(draw, { ...box, kind, still, from: last.get(page) }));
		})(),
	);
const hide = (page) => within(page.evaluate(draw, { kind: "hide" }));

module.exports.default = async ({ page }) => {
	const locator = Object.getPrototypeOf(page.locator("html"));
	if (!locator[dressed]) {
		locator[dressed] = true;
		const kinds = { click: "press", dblclick: "press", check: "press", uncheck: "press", selectOption: "press", hover: "point", fill: "write", pressSequentially: "write" };
		for (const [name, kind] of Object.entries(kinds)) {
			const own = locator[name];
			if (typeof own !== "function") continue;
			locator[name] = async function (...args) {
				await show(this, kind);
				return own.apply(this, args);
			};
		}
		const { dragTo, screenshot } = locator;
		locator.dragTo = async function (target, ...rest) {
			await show(this, "press");
			const done = await dragTo.call(this, target, ...rest);
			await show(target, "press");
			return done;
		};
		// A picture is of the page alone.
		locator.screenshot = async function (...args) {
			await hide(this.page());
			return screenshot.apply(this, args);
		};
	}
	// In a new page, the pointer is where it was in the one before.
	page.on("domcontentloaded", () => last.has(page) && within(page.evaluate(draw, { kind: "rest", from: last.get(page) })));
	const { screenshot } = page;
	page.screenshot = async (...args) => {
		await hide(page);
		return screenshot.apply(page, args);
	};
};

/** Runs in the page: scrolls to `el` as a hand does, when it is out of sight. */
async function reach(el, still) {
	const b = el.getBoundingClientRect();
	const x = b.x + b.width / 2;
	const y = b.y + b.height / 2;
	if (x >= 0 && x <= innerWidth && y >= 0 && y <= innerHeight) return;
	still ??= matchMedia("(prefers-reduced-motion: reduce)").matches;
	// Where each box that scrolls ends up, then the way there. By hand: Chromium does not scroll smoothly where Windows'
	// animations are off, and Pier's may be on.
	const boxes = [];
	for (let e = el.parentElement; e; e = e.parentElement) boxes.push([e, e.scrollLeft, e.scrollTop]);
	el.scrollIntoView({ behavior: "instant", block: "center", inline: "nearest" });
	const ways = boxes.map(([e, left, top]) => [e, left, top, e.scrollLeft, e.scrollTop]).filter(([, l, t, l2, t2]) => l !== l2 || t !== t2);
	if (still || !ways.length) return;
	const go = (k) => ways.forEach(([e, l, t, l2, t2]) => e.scrollTo({ left: l + (l2 - l) * k, top: t + (t2 - t) * k, behavior: "instant" }));
	go(0);
	const ms = 450;
	const start = performance.now();
	await new Promise((done) => {
		const step = () => {
			const t = Math.min((performance.now() - start) / ms, 1);
			go(t * t * t * (10 - 15 * t + 6 * t * t));
			if (t < 1) requestAnimationFrame(step);
			else done();
		};
		step();
	});
}

/** Runs in the page, alone: nothing from outside it. Nothing here can be clicked, read by Pi or by a screen reader. */
async function draw({ x, y, width, height, kind, still, from }) {
	const key = Symbol.for("pier.pointer");
	const wait = (ms) => new Promise((done) => setTimeout(done, ms));
	let p = window[key];
	if (kind === "hide") {
		if (!p) return;
		p.host.style.visibility = "hidden";
		clearTimeout(p.back);
		p.back = setTimeout(() => (p.host.style.visibility = "visible"), 1000);
		return wait(40); // drawn without it
	}
	if (!p?.host.isConnected) {
		const host = document.createElement("div");
		host.setAttribute("aria-hidden", "true");
		host.popover = "manual"; // over the page's own dialogs
		const style = { all: "initial", position: "fixed", inset: "0", width: "auto", height: "auto", margin: "0", padding: "0", border: "0", background: "none", overflow: "hidden", pointerEvents: "none", zIndex: "2147483647" };
		Object.assign(host.style, style);
		const root = host.attachShadow({ mode: "closed" });
		const make = (tag, style) => {
			const el = document.createElement(tag);
			Object.assign(el.style, { position: "absolute", left: "0", top: "0", ...style });
			return el;
		};
		const mark = make("div", { boxSizing: "border-box", border: "2px solid #4c8dff", opacity: "0" });
		const arrow = make("div", { opacity: "0", transition: "opacity .25s", filter: "drop-shadow(0 1px 3px rgba(0,0,0,.35))", willChange: "transform" });
		const ns = "http://www.w3.org/2000/svg";
		const svg = document.createElementNS(ns, "svg");
		svg.setAttribute("width", "20");
		svg.setAttribute("height", "22");
		Object.assign(svg.style, { display: "block", transformOrigin: "2px 2px" });
		const path = document.createElementNS(ns, "path");
		for (const [name, value] of Object.entries({ d: "M2 2 L2 17.5 L6.4 13.6 L9.4 20 L12.2 18.7 L9.3 12.5 L15.2 12.2 Z", fill: "#1d2430", stroke: "#fff", "stroke-width": "1.5", "stroke-linejoin": "round" }))
			path.setAttribute(name, value);
		svg.append(path);
		const name = make("div", { left: "14px", top: "17px", padding: "2px 6px", borderRadius: "7px", background: "#1d2430", color: "#fff", font: "600 11px/14px system-ui, sans-serif" });
		name.textContent = "Pi";
		arrow.append(svg, name);
		root.append(mark, arrow);
		document.documentElement.append(host);
		p = window[key] = { host, mark, arrow, svg, at: from };
	}
	p.host.style.visibility = "visible";
	try {
		p.host.hidePopover();
	} catch {}
	try {
		p.host.showPopover();
	} catch {}
	still ??= matchMedia("(prefers-reduced-motion: reduce)").matches;
	const inside = (v, most) => Math.min(Math.max(v, 4), most - 4);
	const place = (at) => `translate(${at.x - 2}px, ${at.y - 2}px)`;
	// At rest it fades, then goes.
	const rest = () => {
		clearTimeout(p.rest);
		p.rest = setTimeout(() => {
			p.arrow.style.opacity = "0.45";
			p.rest = setTimeout(() => (p.arrow.style.opacity = "0"), 20000);
		}, 3000);
	};
	p.arrow.style.opacity = "1";
	if (kind === "rest") {
		p.arrow.style.transform = place(p.at);
		rest();
		return p.at;
	}
	// In a field, near where its words start; else the middle, where the click goes.
	const to = { x: inside(x + (kind === "write" ? Math.min(width / 2, 70) : width / 2), innerWidth), y: inside(y + height / 2, innerHeight) };
	const start = p.at ?? { x: innerWidth / 2, y: innerHeight * 0.6 };
	const [dx, dy] = [to.x - start.x, to.y - start.y];
	const far = Math.hypot(dx, dy);
	// As a hand goes: longer for a longer way, but not as much; it speeds up, then slows down for the last of it, along a
	// slight curve. Each point is computed here: the browser then moves the arrow by itself, at the screen's own rate.
	const ms = still || far < 2 ? 0 : Math.min(180 + 17 * Math.sqrt(far), 700);
	const bend = Math.min(far * 0.1, 45) * (dx * dy > 0 ? -1 : 1);
	const path = Array.from({ length: 49 }, (_, i) => {
		const t = (i / 48) ** 0.85;
		const gone = t * t * t * (10 - 15 * t + 6 * t * t);
		const aside = (bend * 4 * gone * (1 - gone)) / (far || 1);
		return { transform: place({ x: start.x + dx * gone - dy * aside, y: start.y + dy * gone + dx * aside }) };
	});
	p.arrow.style.transform = place(to);
	if (ms) p.arrow.animate(path, { duration: ms });
	p.at = to;
	if (ms) await wait(ms);
	if (kind === "press" && !still) {
		p.svg.animate([{ transform: "scale(1)" }, { transform: "scale(.82)", offset: 0.35 }, { transform: "scale(1)" }], { duration: 220, easing: "ease-out" });
		await wait(70); // the click comes as it is down
	}
	// A press: a ring that opens. Words: the field, for a moment.
	const around = kind === "write" ? { x: x - 3, y: y - 3, w: width + 6, h: height + 6, r: 6 } : { x: to.x - 14, y: to.y - 14, w: 28, h: 28, r: 14 };
	if (kind !== "point") {
		Object.assign(p.mark.style, { width: `${around.w}px`, height: `${around.h}px`, borderRadius: `${around.r}px` });
		const at = `translate(${around.x}px, ${around.y}px)`;
		const frames = kind === "write" || still
			? [{ transform: at, opacity: 0.9 }, { transform: at, opacity: 0.9, offset: 0.6 }, { transform: at, opacity: 0 }]
			: [{ transform: `${at} scale(.3)`, opacity: 0.9 }, { transform: `${at} scale(1.15)`, opacity: 0 }];
		p.mark.animate(frames, { duration: kind === "write" ? 900 : 380, easing: "ease-out" });
	}
	rest();
	return to;
}

// ---------------------------------------------------------------------------------------------- the page, in short
//
// Playwright writes a page as a tree, with a line for each box around a box and for each address: 60 KB for Wikipedia's
// home, which Pi pays for at each look. Here the boxes that say nothing go, a paragraph and its links are one line, and
// after a gesture only what changed is said.

// Characters given of a page: when Pi asks to read it, and after a gesture.
const READ_MAX = 16000;
const LOOK_MAX = 7000;
const BOXES = new Set(["generic", "text", "paragraph", "list", "listitem", "rowgroup", "none", "presentation"]);
const IN_LINE = new Set(["text", "generic", "link", "strong", "emphasis", "code", "superscript", "subscript", "mark", "time", "insertion", "deletion"]);
// What Pi works with is kept when a page is too long for all of it.
const FIRST = /^(heading|search|textbox|searchbox|combobox|button|checkbox|radio|switch|slider|spinbutton|listbox|option|tab|dialog|alertdialog|alert|status|main|form|iframe)$/;

const unquoted = (text) => {
	try {
		return text.startsWith('"') ? JSON.parse(text) : text;
	} catch {
		return text;
	}
};

/** The tree of a snapshot: {role, name, marks, text, children}; a line not understood is kept as it is (`raw`). */
function tree(yaml) {
	const root = { children: [] };
	const open = [[-1, root]];
	for (const line of yaml.split(/\r?\n/)) {
		if (!line.trim()) continue;
		const deep = line.length - line.trimStart().length;
		let said = line.trim().replace(/^- /, "");
		if (said.startsWith("/url:")) continue;
		// YAML puts a whole key with odd signs in it between single quotes.
		const quoted = /^'((?:[^']|'')*)'(.*)$/.exec(said);
		if (quoted) said = quoted[1].replace(/''/g, "'") + quoted[2];
		const m = /^([a-z]+)(?: ("(?:[^"\\]|\\.)*"|\/.*\/))?((?: \[[^\]]*\])*)(?::(?: (.*))?)?$/s.exec(said);
		const node = m ? { role: m[1], name: m[2] ?? "", marks: m[3] ?? "", text: unquoted(m[4] ?? ""), children: [] } : { raw: said, marks: "", text: "", children: [] };
		while (open.at(-1)[0] >= deep) open.pop();
		open.at(-1)[1].children.push(node);
		open.push([deep, node]);
	}
	return root.children;
}

/** The lines of a page, in short. Each says whether it comes first (`first`) and whether it is in the page's `main`. */
function brief(yaml) {
	const lines = [];
	const isClicked = (n) => n.marks.includes("[cursor=pointer]");
	const marks = (n) => n.marks.replace(" [cursor=pointer]", "").replace(" [active]", "");
	const isBox = (n) => BOXES.has(n.role) && !n.name && !isClicked(n);
	/** The node and what is in it as words in a line; null when there is more than words and links. */
	const inLine = (n) => {
		if (n.raw || !IN_LINE.has(n.role) || (n.name && n.role !== "link")) return null;
		const inside = n.children.map(inLine);
		if (inside.includes(null)) return null;
		const words = [n.text, ...inside].filter(Boolean).join(" ");
		if (n.role !== "link" && !isClicked(n)) return words;
		return `${JSON.stringify(n.name ? unquoted(n.name) : words)}${marks(n)}`;
	};
	const add = (n, deep, main, text) => {
		if (text && text !== lines.at(-1)?.words) lines.push({ text: `${"  ".repeat(deep)}- ${text}`, first: FIRST.test(n.role ?? ""), main, words: unquoted(n.name ?? "") });
	};
	const walk = (n, deep, main) => {
		main ||= n.role === "main";
		const inside = n.children.map(inLine);
		const words = inside.includes(null) ? null : [n.text, ...inside].filter(Boolean).join(" ");
		if (n.raw) add(n, deep, main, n.raw);
		else if (isBox(n)) {
			if (words !== null) return add(n, deep, main, words);
			if (n.text) add(n, deep, main, n.text);
			return all(n.children, deep, main);
		} else add(n, deep, main, `${n.role}${n.name && ` ${n.name}`}${marks(n)}${words && words !== unquoted(n.name) ? `: ${words}` : n.text && words === null ? `: ${n.text}` : ""}`);
		if (words === null || n.raw) all(n.children, deep + 1, main);
	};
	/** Each node; words and the links among them, side by side, are one line. */
	const all = (nodes, deep, main) => {
		for (let i = 0; i < nodes.length; i++) {
			let end = i;
			while (end < nodes.length && inLine(nodes[end]) !== null) end++;
			const run = nodes.slice(i, end);
			if (run.length > 1 && run.some((n) => n.role === "text")) {
				add({}, deep, main, run.map(inLine).filter(Boolean).join(" "));
				i = end - 1;
			} else walk(nodes[i], deep, main);
		}
	};
	all(tree(yaml), 0, false);
	return lines;
}

/** `lines` in at most `most` characters: what Pi works with, then the page's main part, then the rest. */
function cut(lines, most) {
	const kept = new Set();
	let size = 0;
	for (const wanted of [(l) => l.first && l.main, (l) => l.first, (l) => l.main, () => true])
		for (const [i, l] of lines.entries()) {
			if (kept.has(i) || !wanted(l)) continue;
			if (size + l.text.length >= most) break;
			kept.add(i);
			size += l.text.length + 1;
		}
	const left = lines.length - kept.size;
	const text = lines.flatMap((l, i) => (kept.has(i) ? [l.text] : kept.has(i - 1) || i === 0 ? ["…"] : []));
	if (left) text.push(`(${left} lines left out, at each "…". browser_find looks for words in the whole page; browser_snapshot with a "target" gives one part of it.)`);
	return text.join("\n");
}

// The page as Pi last got it, to say only what changed since.
let known = null;

/** The page now, in short: whole when Pi does not know it, else what changed. `asked`: Pi asks to read it (`args`). */
async function look(call, asked, args = {}) {
	const result = await call("browser_snapshot", args);
	const said = words(result);
	const yaml = /```yaml\r?\n(.*?)\r?\n?```/s.exec(said);
	if (result.isError || !yaml) return said; // a dialog is open, no page yet: said as it is
	const head = said.slice(0, yaml.index).replace(/### Snapshot[^\n]*\n$/, "").trimEnd();
	const lines = brief(yaml[1]);
	if (args.target || args.depth !== undefined) return `${head}\n### Part of the page\n${cut(lines, READ_MAX)}`;
	const address = /^- Page URL: (.+)$/m.exec(said)?.[1].split("#")[0];
	const before = !asked && known?.address === address ? new Set(known.lines) : null;
	known = { address, lines: lines.map((l) => l.text) };
	if (before) {
		const now = new Set(known.lines);
		const fresh = lines.filter((l) => !before.has(l.text));
		const gone = [...before].filter((l) => !now.has(l)).length;
		if (!fresh.length && !gone) return `${head}\nNothing changed on the page.`;
		if (fresh.length < lines.length / 2) return `${head}\n### New or changed on the page${gone ? ` (${gone} lines are gone or changed)` : ""}\n${cut(fresh, LOOK_MAX)}`;
	}
	return `${head}\n### Page, in short\n${cut(lines, asked ? READ_MAX : LOOK_MAX)}`;
}

// ------------------------------------------------------------------------------------------- several steps in one

const STEPS_MAX = 20;
const STEPS = {
	name: "browser_steps",
	description:
		"Several gestures on the page in one call, in order: fill a form and send it, go through a menu. Prefer it to one call per gesture. " +
		"Stops at the first that fails or that leads to another site. Returns the page, or what changed on it, once at the end.",
	inputSchema: {
		type: "object",
		properties: {
			steps: {
				type: "array",
				minItems: 1,
				maxItems: STEPS_MAX,
				items: {
					type: "object",
					properties: {
						do: { type: "string", enum: ["click", "type", "select", "check", "uncheck", "press", "hover", "wait", "open"] },
						target: { type: "string", description: "The element's ref as the page gives it (e12), or a selector; not words. Only type goes without: where the keyboard is" },
						element: { type: "string", description: "What it is, in words the user reads" },
						text: { type: "string", description: "type: the words, in place of those there. select: the option. press: the key (Enter). wait: words to wait for. open: the address" },
						enter: { type: "boolean", description: "type: press Enter after" },
					},
					required: ["do"],
				},
			},
		},
		required: ["steps"],
	},
};
// Playwright's own tools whose answer says the page too, as it is after them.
const GESTURES = new Set(["navigate", "navigate_back", "click", "type", "fill_form", "press_key", "select_option", "hover", "drag", "handle_dialog", "wait_for", "tabs"].map((n) => `browser_${n}`));

// Names models give to keys, and Playwright's.
const KEYS = { return: "Enter", enter: "Enter", esc: "Escape", escape: "Escape", del: "Delete", space: "Space", spacebar: "Space", ctrl: "Control", cmd: "Meta", command: "Meta", option: "Alt", up: "ArrowUp", down: "ArrowDown", left: "ArrowLeft", right: "ArrowRight", pgup: "PageUp", pgdn: "PageDown", pagedown: "PageDown", pageup: "PageUp" };
const keyed = (key) => (key.length > 1 ? key.split("+").map((k) => KEYS[k.toLowerCase()] ?? k).join("+") : key);

/** The server's own tool that does step `n`, and its arguments. */
function asCall(step, n, steps) {
	const { do: what, element, enter } = step;
	const text = said(step);
	// Words with no field named go where the keyboard is: a click before may have opened the field they are for.
	// An option with no list named is of the list just clicked.
	const target = step.target ?? (what === "type" ? ":focus" : what === "select" ? steps[n - 1]?.target : undefined);
	const on = { target, ...(element && { element }) };
	if (["click", "type", "select", "check", "uncheck", "hover"].includes(what) && !target)
		throw new Error(`Nothing was done: step ${n + 1} (${what}) has no "target". Give the element's ref as the page says it, such as e12.`);
	if (["press", "wait", "open", "select"].includes(what) && !text) throw new Error(`Nothing was done: step ${n + 1} (${what}) has no "text".`);
	switch (what) {
		case "click":
			return ["browser_click", on];
		case "type":
			return ["browser_type", { ...on, text, ...(enter && { submit: true }) }];
		case "select":
			return ["browser_select_option", { ...on, values: [text] }];
		case "check":
		case "uncheck":
			return ["browser_fill_form", { fields: [{ ...on, name: element ?? target, type: "checkbox", value: String(what === "check") }] }];
		case "press":
			return ["browser_press_key", { key: keyed(text) }];
		case "hover":
			return ["browser_hover", on];
		case "wait":
			return ["browser_wait_for", { text }];
		case "open":
			return ["browser_navigate", { url: text }];
	}
	throw new Error(`Nothing was done: "${what}" is not a step.`);
}
/** A step's words, under the name models give them; pier-approvals.ts reads the address of `open` in the same order. */
const said = (step) => String(step.text ?? step.key ?? step.url ?? step.value ?? "");

const words = (result) => (result?.content ?? []).map((c) => c.text ?? "").join("\n");
const site = (address) => {
	try {
		return new URL(address).hostname.replace(/^www\./, "");
	} catch {
		return "";
	}
};
/** The site a result says the page is on; undefined when it does not say. */
const siteOf = (result) => {
	const m = /^- Page URL: (.+)$/m.exec(words(result));
	return m ? site(m[1].trim()) : undefined;
};

/** Whether the user has the page: they clicked in it while Pi worked (Pier says so). */
const taken = () =>
	fetch(`${process.env.PLAYWRIGHT_MCP_CDP_ENDPOINT}/pier/turn?now`, { signal: AbortSignal.timeout(1000) }).then(async (r) => (await r.text()) === "wait", () => false);

/** What a result says beside the page, which `look` says: an error, a dialog, a file. */
const beside = (result) =>
	words(result)
		.split(/^(?=### )/m)
		.filter((part) => !/^### (Page|Snapshot|Open tabs)\b/.test(part))
		.map((part) => part.replace(/^- New console entries: .*\n?/gm, "").replace(/^### Events\s*$/, "").trim())
		.filter(Boolean)
		.join("\n");

const answer = (parts, isError) => ({ content: [{ type: "text", text: parts.filter(Boolean).join("\n") }], ...(isError && { isError }) });

/** Does `steps` with `call(tool, arguments)`, one after the other; `after(n)` once each is done. */
async function run(steps, call, after = () => {}) {
	if (!Array.isArray(steps) || !steps.length || steps.length > STEPS_MAX) throw new Error(`From 1 to ${STEPS_MAX} steps`);
	let calls;
	try {
		calls = steps.map(asCall); // all understood before the first is done
	} catch (e) {
		// With the page when Pi has not read it: it cannot name what it does not see.
		return answer([e.message, known ? "" : await look(call)], true);
	}
	const stop = async (why, result) => answer([why, beside(result), await look(call)], true);
	// The user allowed the site the page is on: a step that leads elsewhere is the last.
	let here = steps[0].do === "open" ? site(said(steps[0])) : site(JSON.parse(/^### Result\r?\n(".*")$/m.exec(words(await call("browser_evaluate", { function: "() => location.href" })))?.[1] ?? '""'));
	for (const [i, [tool, args]] of calls.entries()) {
		if (i && (await taken())) return stop(`Stopped after step ${i} of ${steps.length}: the user took the page. The next steps are not done.`);
		const result = await call(tool, args);
		const step = `step ${i + 1} of ${steps.length} (${steps[i].do}${steps[i].element ?? steps[i].target ? ` ${steps[i].element ?? steps[i].target}` : ""})`;
		if (result.isError) return stop(`Stopped: ${step} failed.${i ? " The ones before are done." : ""}`, result);
		if (steps[i].do === "open") here = site(said(steps[i]));
		const now = siteOf(result);
		if (i + 1 < steps.length && now !== undefined && now !== here) return stop(`Stopped after ${step}: the page is now on another site, ${now || "a blank page"}. The next steps are not done.`);
		after(i + 1);
	}
	return answer([steps.length === 1 ? "Done." : `${steps.length} steps done.`, await look(call)]);
}

/** One of Playwright's own gestures, or its snapshot, answered with the page in short. */
async function one(tool, args, call) {
	if (tool === "browser_snapshot") return answer([await look(call, true, args)]);
	const result = await call(tool, tool === "browser_press_key" && typeof args.key === "string" ? { ...args, key: keyed(args.key) } : args);
	return answer([beside(result), await look(call)], result.isError);
}

/** The program of Playwright's MCP server: npx puts its folder first on PATH. */
function program() {
	for (const dir of (process.env.PATH ?? "").split(process.platform === "win32" ? ";" : ":")) {
		const file = join(dirname(dir), "@playwright", "mcp", "cli.js");
		if (dir && existsSync(file)) return file;
	}
	throw new Error("Playwright's MCP server is not there: start this file with npx -p @playwright/mcp");
}

/** Lines of JSON from `stream`. Not `readline`: it also cuts at U+2028, which JSON keeps as it is. */
function lines(stream, each) {
	let rest = "";
	stream.setEncoding("utf8");
	stream.on("data", (piece) => {
		const all = (rest + piece).split("\n");
		rest = all.pop();
		for (const line of all) if (line.trim()) each(line);
	});
}

function serve() {
	const env = {
		// Pier's pages answer fast: half a second after each gesture was most of its time.
		PLAYWRIGHT_MCP_TIMEOUT_SETTLE: "250",
		// The code of each gesture, said again in its answer: Pi pays for it and does not use it.
		PLAYWRIGHT_MCP_CODEGEN: "none",
		...process.env,
		PLAYWRIGHT_MCP_INIT_PAGE: __filename,
	};
	const server = spawn(process.execPath, [program(), "--snapshot-mode", "none", ...process.argv.slice(2)], { env, stdio: ["pipe", "pipe", "inherit"], windowsHide: true });
	const toServer = (message) => server.stdin.write(`${typeof message === "string" ? message : JSON.stringify(message)}\n`);
	const toPi = (message) => process.stdout.write(`${typeof message === "string" ? message : JSON.stringify(message)}\n`);
	const parse = (line) => {
		try {
			return JSON.parse(line);
		} catch {
			return {};
		}
	};
	const [mine, lists, stopped] = [new Map(), new Set(), new Set()];
	let count = 0;
	const call = (of) => (name, args) =>
		new Promise((done, fail) => {
			if (stopped.has(of)) return fail(new Error("Stopped by the user"));
			const id = `pier-${++count}`;
			mine.set(id, { of, done: (m) => (m.error ? fail(new Error(m.error.message)) : done(m.result)) });
			toServer({ jsonrpc: "2.0", id, method: "tools/call", params: { name, arguments: args } });
		});

	lines(process.stdin, async (line) => {
		const m = parse(line);
		if (m.method === "tools/list") lists.add(m.id);
		if (m.method === "notifications/cancelled") {
			const of = m.params?.requestId;
			for (const [id, asked] of mine) {
				if (asked.of !== of) continue;
				stopped.add(of);
				toServer({ ...m, params: { ...m.params, requestId: id } });
				return;
			}
		}
		const { name, arguments: args = {} } = m.params ?? {};
		const isMine = m.method === "tools/call" && (name === STEPS.name || GESTURES.has(name) || (name === "browser_snapshot" && args.filename === undefined));
		if (!isMine) return toServer(line);
		const token = m.params._meta?.progressToken;
		// Pi waits a minute for an answer, from the last progress it hears of.
		const after = (progress) => token !== undefined && toPi({ jsonrpc: "2.0", method: "notifications/progress", params: { progressToken: token, progress, total: args.steps.length } });
		const result = await (name === STEPS.name ? run(args.steps, call(m.id), after) : one(name, args, call(m.id))).catch((e) => ({ content: [{ type: "text", text: e.message }], isError: true }));
		if (!stopped.delete(m.id)) toPi({ jsonrpc: "2.0", id: m.id, result });
	});
	lines(server.stdout, (line) => {
		// Only what this file asked, or the list it adds to, is looked into: a picture is megabytes of text.
		const m = mine.size || lists.size ? parse(line) : {};
		if (mine.has(m.id) && !m.method) {
			const asked = mine.get(m.id);
			mine.delete(m.id);
			return asked.done(m);
		}
		if (!m.method && lists.delete(m.id) && m.result?.tools) {
			m.result.tools.push(STEPS);
			const opens = m.result.tools.find((t) => t.name === "browser_navigate");
			if (opens) opens.description = "Opens an address, and gives the page in short, with the ref of each element.";
			return toPi(m);
		}
		toPi(line);
	});
	process.stdin.on("end", () => server.stdin.end());
	server.stdin.on("error", () => {});
	server.on("exit", (code) => process.exit(code ?? 1));
	process.on("exit", () => server.kill());
}

Object.assign(module.exports, { brief, cut, keyed });
if (require.main === module) serve();

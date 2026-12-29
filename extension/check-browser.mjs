// Drives a page nobody sees (Pier's own WebView2) through pier-browser.cjs, as Pi does. By hand, on Windows:
//   cargo test --bin pier --no-run
//   npx -y -p @playwright/mcp@0.0.86 node extension/check-browser.mjs <that test program>
import { spawn } from "node:child_process";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

let failed = 0;
const check = (ok, what, more = "") => {
	console.log(`${ok ? "ok  " : "FAIL"} ${what}${ok ? "" : `\n${more}`}`);
	if (!ok) failed++;
};
const dir = mkdtempSync(join(tmpdir(), "pier-check-browser-"));
const html = `<!doctype html><meta charset=utf-8><title>Shop</title><h1>Shop</h1>
<form onsubmit="event.preventDefault();document.title='sent '+n.value+' '+s.value+' '+c.checked"><label>Name <input id=n></label>
<label>Size <select id=s><option>small<option>large</select></label><label><input type=checkbox id=c> Gift</label><button>Send</button></form>
<p style="margin-top:1500px"><a href="http://localhost:PORT/other">Elsewhere</a> <button id=far onclick="document.title='far'">Far\u2028away</button></p>
<script>window.seen=[];for(const t of ['pointerdown','input'])addEventListener(t,e=>seen.push([t,Math.round(e.clientX),performance.now()]),true)</script>`;
const web = createServer((_, r) => r.setHeader("content-type", "text/html").end(html.replace("PORT", web.address().port)));
await new Promise((r) => web.listen(0, "127.0.0.1", r));
const home = `http://127.0.0.1:${web.address().port}/`;

// Pier, in front of the page, for what the pointer asks it.
let moves = "yes";
const pier = createServer(async (q, r) => {
	if (q.url === "/pier/moves") return r.end(moves);
	if (q.url.startsWith("/pier/")) return r.end("go");
	r.setHeader("content-type", "application/json").end(await (await fetch(`http://127.0.0.1:${port}${q.url}`)).text());
});
await new Promise((r) => pier.listen(0, "127.0.0.1", r));
const probe = createServer();
await new Promise((r) => probe.listen(0, "127.0.0.1", r));
const port = probe.address().port;
await new Promise((r) => probe.close(r));
const page = spawn(process.argv[2], ["a_page_nobody_sees", "--ignored", "--nocapture"], { env: { ...process.env, PIER_PORT: String(port), PIER_DATA: join(dir, "data") }, stdio: "inherit", windowsHide: true });
for (let i = 0; i < 100; i++) {
	if (await fetch(`http://127.0.0.1:${port}/json/version`).then((r) => r.ok, () => false)) break;
	await new Promise((r) => setTimeout(r, 100));
}

const server = spawn(process.execPath, [fileURLToPath(new URL("pier-browser.cjs", import.meta.url))], { env: { ...process.env, PLAYWRIGHT_MCP_CDP_ENDPOINT: `http://127.0.0.1:${pier.address().port}` }, stdio: ["pipe", "pipe", "inherit"], cwd: dir, windowsHide: true });
const waits = new Map();
const progress = [];
let rest = "";
let count = 0;
server.stdout.setEncoding("utf8").on("data", (piece) => {
	const all = (rest + piece).split("\n");
	rest = all.pop();
	for (const line of all) {
		const m = JSON.parse(line);
		if (m.method === "notifications/progress") progress.push(m.params.progress);
		waits.get(m.id)?.(m);
	}
});
const ask = (method, params) => new Promise((done) => (waits.set(++count, done), server.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: count, method, params })}\n`)));
const call = async (name, args = {}, meta) => {
	const at = Date.now();
	const m = await ask("tools/call", { name, arguments: args, ...(meta && { _meta: meta }) });
	return { ms: Date.now() - at, error: Boolean(m.error ?? m.result?.isError), text: (m.result?.content ?? []).map((c) => c.text ?? "").join("\n") || JSON.stringify(m.error ?? ""), image: m.result?.content?.find((c) => c.type === "image")?.data };
};
const title = async () => (await call("browser_evaluate", { function: "() => document.title" })).text;

await ask("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "check", version: "1" } });
server.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n');
const tools = (await ask("tools/list", {})).result.tools.map((t) => t.name);
check(tools.includes("browser_click") && tools.includes("browser_steps"), "the server's tools, and the one added", tools);
let r = await call("browser_navigate", { url: home });
check(r.text.includes("### Page, in short") && !r.text.includes(".playwright-mcp"), "an address opened gives the page, not a file", r.text);
const ref = (text) => new RegExp(`${text}.*?\\[ref=(e\\d+)\\]`).exec(r.text)?.[1];
const [name, size, gift, send] = [ref('textbox "Name"'), ref('combobox "Size"'), ref('checkbox "Gift"'), ref('button "Send"')];
check(name && size && gift && send, "the page is read", r.text);
r = await call("browser_click", { target: name, element: "Name" });
check(!r.error && r.ms < 2500, `a click, in ${r.ms} ms`, r.text);
check(!r.text.includes('button "Send"') && r.text.length < 700, "after it, only what changed", r.text);
check(!/Pi\b/.test(r.text) && !r.text.includes("Ran Playwright"), "the pointer is not in what Pi reads, nor the code", r.text);
const drawn = "() => { const p = window[Symbol.for('pier.pointer')]; const b = n.getBoundingClientRect(); return p && p.host.isConnected && p.arrow.style.opacity === '1' && Math.abs(p.at.x - (b.x + b.width / 2)) < 2 && document.elementFromPoint(p.at.x, p.at.y) === n }";
r = await call("browser_evaluate", { function: drawn });
check(r.text.includes("true"), "the pointer is on the field, and under it the field takes the clicks", r.text);
// Its way, frame after frame: no jump, and not a straight line.
await call("browser_evaluate", { function: "() => { const p = window[Symbol.for('pier.pointer')]; window.way = []; const look = () => { const m = new DOMMatrix(getComputedStyle(p.arrow).transform); way.push([performance.now(), m.e, m.f]); window.way && requestAnimationFrame(look); }; look(); }" });
r = await call("browser_click", { target: send, element: "Send" });
r = await call("browser_evaluate", { function: `() => {
  const [a, b] = [way[0], way.at(-1)], far = Math.hypot(b[1] - a[1], b[2] - a[2]);
  const moving = way.filter((w, i) => i && (w[1] !== way[i - 1][1] || w[2] !== way[i - 1][2]));
  const speed = Math.max(...way.slice(1).map((w, i) => Math.hypot(w[1] - way[i][1], w[2] - way[i][2]) / Math.max(w[0] - way[i][0], 1)));
  const off = Math.max(...way.map((w) => Math.abs((b[1] - a[1]) * (w[2] - a[2]) - (b[2] - a[2]) * (w[1] - a[1])) / far));
  window.way = null;
  return { far: Math.round(far), frames: moving.length, ms: Math.round(moving.at(-1)[0] - moving[0][0]), speed: +speed.toFixed(2), off: Math.round(off) };
}` });
const way = JSON.parse(/\{[^]*?\}/.exec(r.text)?.[0] ?? "{}");
check(way.frames > 10 && way.ms > 180 && way.speed < (way.far / way.ms) * 4 && way.off > 1, `the pointer glides: ${JSON.stringify(way)}`, r.text);
r = await call("browser_take_screenshot", {});
check(r.image, "a picture", r.text.slice(0, 300));
if (r.image) writeFileSync(join(dir, "alone.png"), Buffer.from(r.image, "base64"));

r = await call("browser_steps", { steps: [{ do: "type", target: name, text: "Ada\u2028L" }, { do: "select", target: size, text: "large" }, { do: "check", target: gift }, { do: "click", target: send, element: "Send" }] }, { progressToken: 7 });
check(!r.error && r.text.startsWith("4 steps done.") && r.text.includes("New or changed on the page") && r.ms < 6000, `a form in one call, in ${r.ms} ms`, r.text);
check(/sent Ada.L large true/s.test(await title()), "all of it is there", await title());
check(progress.join() === "1,2,3,4", "Pi hears of each step", progress);
const scrolls = () => call("browser_evaluate", { function: "() => { window.tops = [scrollY]; addEventListener('scroll', () => tops.push(scrollY)); }" });
await scrolls();
r = await call("browser_steps", { steps: [{ do: "click", target: "#far" }, { do: "click", target: "#nothing" }, { do: "click", target: send }] });
check(r.error && r.text.startsWith("Stopped: step 2 of 3 (click #nothing) failed"), "stops at the one that fails", r.text);
r.tops = JSON.parse(/\[[^\]]*\]/.exec((await call("browser_evaluate", { function: "() => tops" })).text)[0]);
check(r.tops.length > 8 && Math.max(...r.tops.slice(1).map((t, i) => Math.abs(t - r.tops[i]))) < 500, `the page scrolls smoothly, in ${r.tops.length} frames`, r.tops.join());
check((await title()).includes("far"), "the ones before it are done, not those after");
r = await call("browser_steps", { steps: [{ do: "click", target: "a" }, { do: "click", target: "#far" }] });
check(r.error && r.text.startsWith("Stopped after step 1 of 2 (click a): the page is now on another site, localhost"), "stops when the page goes to another site", r.text);
check(!(await title()).includes("far"), "nothing is done there");
r = await call("browser_steps", { steps: [{ do: "dance" }] });
check(r.error && r.text.includes('"dance" is not a step'), "a step it does not know", r.text);
r = await call("browser_steps", { steps: [{ do: "click", element: "the button" }] });
check(r.error && r.text.includes('has no "target"') && r.text.length < 300, "a step with no target says so, in a line", r.text);
await call("browser_navigate", { url: home });
r = await call("browser_steps", { steps: [{ do: "click", target: "#n" }, { do: "type", text: "Ada" }, { do: "press", text: "Return" }] });
check(!r.error && (await title()).includes("sent Ada"), "words go where the click was, and Return is Enter", r.text);
r = await call("browser_steps", { steps: [{ do: "click", target: "#s" }, { do: "select", text: "large" }] });
check(!r.error, "an option goes to the list just clicked", r.text);
r = await call("browser_press_key", { key: "ctrl+a" });
check(!r.error, "keys under their other names", r.text);
r = await call("browser_snapshot");
check(r.text.includes('button "Send"') && r.text.includes("### Page, in short"), "asked, the whole page", r.text);
r = await call("browser_snapshot", { target: "form" });
check(r.text.includes('button "Send"') && !r.text.includes("Elsewhere"), "asked, a part of it", r.text);


// Pointing at an element (`PICK` in src/app/browser.rs): what is chosen is said, and the page does not see the click.
const pick = /const PICK: &str = r#"(.*?)"#;/s.exec(readFileSync(new URL("../src/app/browser.rs", import.meta.url), "utf8"))[1];
await call("browser_navigate", { url: home });
const start = () => call("browser_evaluate", { function: `() => { window.said = undefined; chrome.webview.postMessage = (s) => (window.said = s); ${pick} }` });
const said = async () => (await call("browser_evaluate", { function: "() => window.said + ' ' + document.title + ' ' + document.adoptedStyleSheets.length" })).text;
await start();
await call("browser_click", { target: "form > button" });
r = await said();
check(r.includes('\\"tag\\":\\"button\\",\\"words\\":\\"Send\\",\\"path\\":\\"form > button\\"') && r.includes("Shop 0"), "an element pointed at, the page left as it was", r);
await start();
await call("browser_press_key", { key: "Escape" });
check((await said()).includes("null Shop 0"), "Escape gives up", await said());
await start();
await start();
await call("browser_click", { target: "form > button" });
check((await said()).includes("sent"), "asked twice, it stops", await said());

moves = "no";
r = await call("browser_click", { target: "#far" });
check(!r.error && r.ms < 500, `animations off in Pier: no way is drawn, ${r.ms} ms`, r.text);

console.log(`${failed ? `${failed} failed` : "all good"}; ${dir}`);
server.kill();
page.kill();
process.exit(failed ? 1 : 0);

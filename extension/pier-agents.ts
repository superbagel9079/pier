// Pier's agents: Pi's `subagent` tool, as Pier ships it. Adapted from Pi's example extension (examples/extensions/
// subagent, MIT). Embedded in the Pier binary and loaded with `-e`, beside pier-approvals.ts. What differs:
// - Each agent is a `pi` in RPC mode with Pier's approval extension, in the conversation's permission mode: what it
//   would write or run asks in Pier, as the conversation's own tools do, with the agent's name on the card.
// - Agents run in parallel that may write each get a git worktree of their own, on a branch `pier/<agent>-<n>`:
//   they cannot write over each other's files, and Pier shows each one's changes to merge or discard.
// - Four agents are built in (scout, planner, worker, reviewer); the user's own in ~/.pi/agent/agents win by name.
// No terminal rendering: Pier draws the calls from the tool's details.

import { execFile, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { CONFIG_DIR_NAME, type ExtensionAPI, getAgentDir, parseFrontmatter, ProjectTrustStore, SettingsManager } from "@earendil-works/pi-coding-agent";
import { Type } from "typebox";

const MAX_PARALLEL_TASKS = 8;
const MAX_CONCURRENCY = 4;
const OUTPUT_CAP = 50 * 1024;
// The end of what an agent's Pi wrote on stderr: the part that says why it failed.
const STDERR_CAP = 8000;
// Tools that change files: an agent with any of these (or with every tool) gets a worktree when run in parallel.
const WRITERS = new Set(["write", "edit"]);

type Status = "pending" | "running" | "completed" | "failed" | "aborted";

interface Usage {
	input: number;
	output: number;
	cacheRead: number;
	cacheWrite: number;
	cost: number;
	contextTokens: number;
	turns: number;
}

/** A git worktree an agent worked in: where, its branch, the commit it started from, the repository it belongs to. */
interface Worktree {
	path: string;
	branch: string;
	base: string;
	repo: string;
}

interface SingleResult {
	agent: string;
	agentSource: "pier" | "user" | "project" | "unknown";
	task: string;
	status: Status;
	exitCode: number | null;
	messages: any[];
	stderr: string;
	usage: Usage;
	model?: string;
	stopReason?: string;
	errorMessage?: string;
	step?: number;
	worktree?: Worktree;
}

interface Details {
	mode: "single" | "parallel" | "chain";
	results: SingleResult[];
	isError: boolean;
}

interface AgentConfig {
	name: string;
	description: string;
	tools?: string[];
	model?: string;
	systemPrompt: string;
	source: "pier" | "user" | "project";
	filePath: string;
}

type Scope = "user" | "project" | "both";

// The built-in agents: no model of their own (they take the conversation's), each with what it may use.
const BUILT_IN: AgentConfig[] = [
	{
		name: "scout",
		description: "Fast look through the code: finds what matters for a task and hands it on in short",
		tools: ["read", "grep", "find", "ls", "bash"],
		systemPrompt: `You are a scout. Look through the code quickly and report what another agent needs, so it does not have to read it all again: it has seen none of the files.
Use bash only to read (git log, git show, git diff). Change nothing.
Report: the files that matter, with line ranges and what each holds; the key types and functions, quoted; how the pieces connect; where to start.`,
		source: "pier",
		filePath: "(built into Pier)",
	},
	{
		name: "planner",
		description: "Turns findings and a request into a plan of small concrete steps",
		tools: ["read", "grep", "find", "ls"],
		systemPrompt: `You plan; you change nothing. From the findings and the request you are given, write: the goal in a sentence; numbered small steps, each naming the file and function; the files to change and to add; the risks. Another agent will follow it as written.`,
		source: "pier",
		filePath: "(built into Pier)",
	},
	{
		name: "worker",
		description: "Does a task with every tool, in a context of its own",
		systemPrompt: `You do the task you are given, on your own, with every tool you need. When done, report: what was done; each file changed and how; anything the main agent should know.`,
		source: "pier",
		filePath: "(built into Pier)",
	},
	{
		name: "reviewer",
		description: "Reviews code for bugs, security and clarity",
		tools: ["read", "grep", "find", "ls", "bash"],
		systemPrompt: `You review code. Use bash only to read (git diff, git log, git show); change nothing and build nothing.
Report, with file:line for each: what must be fixed, what should be, what could be better; then the whole in two or three sentences.`,
		source: "pier",
		filePath: "(built into Pier)",
	},
];

function toolList(value: unknown): string[] | undefined {
	const raw = Array.isArray(value) ? value : typeof value === "string" ? value.split(",") : [];
	const tools = raw.filter((t): t is string => typeof t === "string").map((t) => t.trim()).filter(Boolean);
	return tools.length > 0 ? tools : undefined;
}

function agentsIn(dir: string, source: "user" | "project"): AgentConfig[] {
	let entries: fs.Dirent[];
	try {
		entries = fs.readdirSync(dir, { withFileTypes: true });
	} catch {
		return [];
	}
	const out: AgentConfig[] = [];
	for (const entry of entries) {
		if (!entry.name.endsWith(".md") || (!entry.isFile() && !entry.isSymbolicLink())) continue;
		const filePath = path.join(dir, entry.name);
		try {
			const { frontmatter, body } = parseFrontmatter<Record<string, unknown>>(fs.readFileSync(filePath, "utf-8"));
			if (typeof frontmatter.name !== "string" || typeof frontmatter.description !== "string") continue;
			out.push({
				name: frontmatter.name,
				description: frontmatter.description,
				tools: toolList(frontmatter.tools),
				model: typeof frontmatter.model === "string" ? frontmatter.model : undefined,
				systemPrompt: body,
				source,
				filePath,
			});
		} catch {
			// One bad file does not hide the others.
		}
	}
	return out;
}

function projectAgentsDir(cwd: string): string | null {
	for (let dir = cwd; ; dir = path.dirname(dir)) {
		const candidate = path.join(dir, CONFIG_DIR_NAME, "agents");
		try {
			if (fs.statSync(candidate).isDirectory()) return candidate;
		} catch {
			// not here
		}
		if (path.dirname(dir) === dir) return null;
	}
}

/** Pier's agents, then the user's, then (when asked) the project's: a later one replaces an earlier of its name. */
function discover(cwd: string, scope: Scope): AgentConfig[] {
	const map = new Map<string, AgentConfig>();
	if (scope !== "project") {
		for (const a of BUILT_IN) map.set(a.name, a);
		for (const a of agentsIn(path.join(getAgentDir(), "agents"), "user")) map.set(a.name, a);
	}
	const projectDir = scope === "user" ? null : projectAgentsDir(cwd);
	if (projectDir) for (const a of agentsIn(projectDir, "project")) map.set(a.name, a);
	return [...map.values()];
}

function finalOutput(messages: any[]): string {
	for (let i = messages.length - 1; i >= 0; i--) {
		const msg = messages[i];
		if (msg.role !== "assistant") continue;
		for (const part of msg.content ?? []) if (part.type === "text") return part.text;
	}
	return "";
}

const failed = (r: SingleResult) => r.status === "failed" || r.status === "aborted";

function resultOutput(r: SingleResult): string {
	if (!failed(r)) return finalOutput(r.messages) || "(no output)";
	return [r.errorMessage, r.stderr.trim(), finalOutput(r.messages)].filter((s) => s && s.trim()).join("\n\n") || "(no output)";
}

function capped(text: string, cap = OUTPUT_CAP): string {
	if (Buffer.byteLength(text, "utf8") <= cap) return text;
	let cut = text.slice(0, cap);
	while (Buffer.byteLength(cut, "utf8") > cap) cut = cut.slice(0, -1);
	return `${cut}\n\n[Answer cut here: the user can read it whole in Pier.]`;
}

async function mapLimited<T, R>(items: T[], limit: number, fn: (item: T, i: number) => Promise<R>): Promise<R[]> {
	const out: R[] = new Array(items.length);
	let next = 0;
	const workers = new Array(Math.max(1, Math.min(limit, items.length))).fill(null).map(async () => {
		while (next < items.length) {
			const i = next++;
			out[i] = await fn(items[i], i);
		}
	});
	await Promise.all(workers);
	return out;
}

function emptyUsage(): Usage {
	return { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, cost: 0, contextTokens: 0, turns: 0 };
}

/** What the agents spent, in the shape Pi adds to the conversation's own total. */
function spent(results: SingleResult[]) {
	const sum = { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, totalTokens: 0, cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, total: 0 } };
	for (const { usage } of results.flatMap((r) => r.messages)) {
		for (const k of ["input", "output", "cacheRead", "cacheWrite", "totalTokens"] as const) sum[k] += usage?.[k] ?? 0;
		for (const k of ["input", "output", "cacheRead", "cacheWrite", "total"] as const) sum.cost[k] += usage?.cost?.[k] ?? 0;
	}
	return sum;
}

function unstarted(agent: string, task: string, step: number | undefined, status: Status, errorMessage?: string): SingleResult {
	return { agent, agentSource: "unknown", task, status, exitCode: null, messages: [], stderr: "", usage: emptyUsage(), errorMessage, step };
}

/** How to start another Pi: the same runtime and script as this one. */
function piInvocation(args: string[]): { command: string; args: string[] } {
	const script = process.argv[1];
	const virtual = script !== undefined && (script.startsWith("/$bunfs/root/") || /^[A-Za-z]:[\\/]~BUN[\\/]root[\\/]/.test(script));
	if (script && !virtual && fs.existsSync(script)) return { command: process.execPath, args: [...process.execArgv, script, ...args] };
	const exe = path.basename(process.execPath).toLowerCase();
	if (!/^(node|bun)(\.exe)?$/.test(exe)) return { command: process.execPath, args };
	return { command: "pi", args };
}

/** Git by its whole path: by its name alone, Windows would run a `git.exe` the project holds. */
function gitProgram(): string {
	if (process.platform !== "win32") return "git";
	const dirs = (process.env.PATH ?? "").split(";").map((d) => d.replace(/"/g, "").trim());
	const found = dirs.filter((d) => path.isAbsolute(d)).map((d) => path.join(d, "git.exe")).find((p) => fs.existsSync(p));
	if (!found) throw new Error("git is not installed");
	return found;
}

/** A program there with the name of one that Pi or its tools start by name (`planted_program` in process.rs). */
function plantedProgram(cwd: string): string | undefined {
	const names = /^(npx|npm|node|git|gh|glab|tea|pwsh|powershell|bash|where|taskkill|uv|uvx|bun|bunx|deno|docker)\.(exe|com|cmd|bat)$/i;
	return process.platform === "win32" ? fs.readdirSync(cwd).find((n) => names.test(n)) : undefined;
}

function git(cwd: string, args: string[]): Promise<string> {
	return new Promise((resolve, reject) => {
		execFile(gitProgram(), args, { cwd, windowsHide: true, env: { ...process.env, GIT_TERMINAL_PROMPT: "0" } }, (err, stdout, stderr) => {
			if (err) reject(new Error((stderr || String(err)).trim()));
			else resolve(stdout.trim());
		});
	});
}

/** A worktree for one agent of a parallel call, on a new branch from HEAD; `undefined` outside a repository or
 *  before its first commit. `cwd` inside the repository maps to the same folder inside the worktree. */
async function newWorktree(cwd: string, agent: string, index: number): Promise<{ worktree: Worktree; cwd: string } | undefined> {
	let repo: string;
	let base: string;
	try {
		repo = path.resolve(await git(cwd, ["rev-parse", "--show-toplevel"]));
		base = await git(repo, ["rev-parse", "HEAD"]);
	} catch {
		return undefined;
	}
	const id = createHash("sha1").update(repo.toLowerCase()).digest("hex").slice(0, 8);
	const root = path.join(process.env.LOCALAPPDATA ?? os.tmpdir(), "pier", "worktrees", `${path.basename(repo)}-${id}`);
	const slug = agent.toLowerCase().replace(/[^a-z0-9-]+/g, "-").replace(/^-+|-+$/g, "") || "agent";
	const stamp = Date.now().toString(36);
	for (let n = 0; n < 20; n++) {
		const name = `${slug}-${stamp}${index}${n ? `-${n}` : ""}`;
		const dir = path.join(root, name);
		const branch = `pier/${name}`;
		if (fs.existsSync(dir)) continue;
		try {
			await git(repo, ["worktree", "add", "-b", branch, dir, base]);
		} catch {
			continue;
		}
		const inside = path.relative(repo, path.resolve(cwd));
		const at = inside && !inside.startsWith("..") ? path.join(dir, inside) : dir;
		fs.mkdirSync(at, { recursive: true }); // a folder not committed yet is not in the worktree
		return { worktree: { path: dir, branch, base, repo }, cwd: at };
	}
	return undefined;
}

/** Removes the copy of an agent that left nothing in it. One with a change, a commit or a file git ignores stays, for
 *  the user to merge or discard. Returns whether it is gone. */
async function removedUnused({ path: dir, branch, base, repo }: Worktree): Promise<boolean> {
	try {
		const left = await git(dir, ["status", "--porcelain", "--untracked-files=normal", "--ignored"]);
		const at = await git(dir, ["rev-parse", "HEAD", branch]);
		if (left || at.split(/\s+/).some((commit) => commit !== base)) return false;
		await git(repo, ["worktree", "remove", dir]);
		await git(repo, ["branch", "-D", branch]);
		return true;
	} catch {
		return false;
	}
}

/** Who to tell when the user changes the mode: the agents at work. */
function modeListeners(): Set<(mode: string) => void> {
	return ((globalThis as any)[Symbol.for("pier.mode.listeners")] ??= new Set());
}

/** The conversation's permission mode, as Pier's approval extension last set it (it shares this Pi process). */
function pierMode(): string {
	const mode = (globalThis as any)[Symbol.for("pier.mode")];
	return typeof mode === "string" ? mode : "supervised";
}

interface Run {
	defaults: { model?: string; thinking?: string };
	agent?: AgentConfig;
	available: AgentConfig[];
	cwd: string;
	worktree?: Worktree;
}

/** The command line of an agent's Pi, and the folder of its prompt file, to remove after. */
async function agentArgs(agent: AgentConfig, defaults: Run["defaults"], approvals: string) {
	const args = ["--mode", "rpc", "--no-session", "-e", approvals];
	// Pier's accounts and roles: the agent's role has a model of its own (pier/worker…), with the next when one runs out.
	const models = process.env.PIER_MODELS_EXTENSION;
	if (models && fs.existsSync(models)) args.push("-e", models);
	const role = models ? pierRole(agent.name) : undefined;
	const model = agent.model ?? role ?? defaults.model;
	if (model) args.push("--model", model);
	if (!agent.model && defaults.thinking) args.push("--thinking", defaults.thinking);
	if (agent.tools?.length) args.push("--tools", agent.tools.join(","));
	// None of its tools can reach an MCP server: Pi would still start them all, and wait up to 10 s for Pier's browser.
	if (agent.tools?.length && !agent.tools.some((t) => /mcp|codemode|tool_search|\*|^[+-]/.test(t))) args.push("--no-mcp");
	let promptDir: string | undefined;
	if (agent.systemPrompt.trim()) {
		promptDir = await fs.promises.mkdtemp(path.join(os.tmpdir(), "pier-agent-"));
		const file = path.join(promptDir, `prompt-${agent.name.replace(/[^\w.-]+/g, "_")}.md`);
		await fs.promises.writeFile(file, agent.systemPrompt, { encoding: "utf-8", mode: 0o600 });
		args.push("--append-system-prompt", file);
	}
	return { args, model, promptDir };
}

/** The conversation's spending, kept by pier-approvals.ts in this same Pi. */
const spend = () => (globalThis as any)[Symbol.for("pier.spend")];

/** An agent's dialog, asked in this conversation with its name on it. Returns the answer to send back, if it waits for one. */
async function answerDialog(ctx: any, req: any, agentName: string, worktree?: Worktree): Promise<object | undefined> {
	if (req.method === "confirm") {
		// Before each request to its model, an agent asks whether the spending limit lets it (pier-approvals.ts).
		if (req.title === "pier-spend") return { confirmed: (await spend()?.mayGoOn(ctx)) ?? true };
		if (!ctx.hasUI) return { confirmed: false };
		let message = req.message ?? "";
		try {
			const envelope = JSON.parse(message);
			if (envelope && typeof envelope === "object" && "pier" in envelope) {
				message = JSON.stringify({ ...envelope, agent: agentName, worktree: worktree?.branch ?? null });
			}
		} catch {
			message = `${agentName}: ${message}`;
		}
		const ok = await ctx.ui.confirm(`${agentName}: ${req.title ?? "Allow?"}`, message, { timeout: req.timeout });
		return { confirmed: ok === true };
	}
	if (req.method === "notify") {
		// Only what Pier's approval extension decided by itself (allowed by the list, refused by the
		// mode): the agent's other notices (an MCP server's warning) are its own business.
		try {
			const envelope = JSON.parse(req.message ?? "");
			if (ctx.hasUI && envelope && typeof envelope === "object" && "pier" in envelope) {
				ctx.ui.notify(JSON.stringify({ ...envelope, agent: agentName }));
			}
		} catch {
			// not Pier's
		}
		return undefined;
	}
	if (req.method === "select" || req.method === "input" || req.method === "editor") return { cancelled: true };
	return undefined;
}

/** Adds a message of the agent to what Pier shows, and what it cost. */
function recordMessage(result: SingleResult, msg: any) {
	// Every message goes to Pier again at each step: what a tool returned stays here, Pier only reads if it failed.
	const { role, toolCallId, isError, usage } = msg;
	result.messages.push(role === "toolResult" ? { role, toolCallId, isError, usage } : msg);
	if (msg.role === "assistant") {
		const u = msg.usage ?? {};
		result.usage.turns++;
		result.usage.input += u.input ?? 0;
		result.usage.output += u.output ?? 0;
		result.usage.cacheRead += u.cacheRead ?? 0;
		result.usage.cacheWrite += u.cacheWrite ?? 0;
		result.usage.cost += u.cost?.total ?? 0;
		spend()?.agents.set(result, result.usage.cost);
		result.usage.contextTokens = u.totalTokens ?? result.usage.contextTokens;
		// The model that wrote it: under a role's model (pier/worker), the one it picked.
		if (msg.provider && msg.model) result.model = `${msg.provider}/${msg.model}`;
		else result.model ||= msg.model;
		result.stopReason = msg.stopReason;
		result.errorMessage = msg.errorMessage;
	}
}

interface Outcome {
	code: number | null;
	error?: Error;
	aborted: boolean;
}

/** How the agent ended, once its Pi is gone. */
function setStatus(result: SingleResult, outcome: Outcome) {
	result.exitCode = outcome.code;
	if (outcome.aborted || result.stopReason === "aborted") {
		result.status = "aborted";
		result.errorMessage ||= "Stopped";
	} else if (outcome.error) {
		result.status = "failed";
		result.errorMessage = `The agent did not start: ${outcome.error.message}`;
	} else if (result.stopReason === "error") {
		result.status = "failed";
	} else if (result.messages.some((m) => m.role === "assistant")) {
		result.status = "completed";
	} else {
		result.status = "failed";
		result.errorMessage ||= `The agent ended without answering (exit ${outcome.code})`;
	}
}

/** Runs an agent's Pi from its start to its end: gives it the mode and the task, and fills `result` as it works. */
function drive(
	ctx: any,
	run: Run,
	result: SingleResult,
	args: string[],
	signal: AbortSignal | undefined,
	onResult: (r: SingleResult) => void,
): Promise<Outcome> {
	const where = run.worktree
		? `\n\n(You work in a git worktree of your own, on branch ${run.worktree.branch}: a copy of the repository at its last commit, so changes not yet committed in the main folder are not here. Other agents work at the same time in their own copies. Leave your changes uncommitted: Pier shows them to the user, who merges them.)`
		: "";

	return new Promise((resolve) => {
		const inv = piInvocation(args);
		let proc: ReturnType<typeof spawn>;
		let settled = false;
		let aborted = false;
		let buffer = "";
		let started = false;
		let ending: ReturnType<typeof setTimeout> | undefined;
		const end = () => {
			proc.stdin?.end();
			setTimeout(stop, 2000);
		};
		const send = (command: object) => {
			if (proc.stdin?.writable) proc.stdin.write(`${JSON.stringify(command)}\n`);
		};
		const stop = () => {
			if (proc.exitCode === null) proc.kill();
		};
		const finish = (code: number | null, error?: Error) => {
			if (settled) return;
			settled = true;
			modeListeners().delete(onMode);
			signal?.removeEventListener("abort", onAbort);
			resolve({ code, error, aborted });
		};
		const onMode = (mode: string) => send({ type: "prompt", message: `/pier-mode ${mode}` });
		const onAbort = () => {
			aborted = true;
			send({ type: "abort" });
			setTimeout(stop, 3000);
		};

		const onLine = (line: string) => {
			if (!line.trim()) return;
			let event: any;
			try {
				event = JSON.parse(line);
			} catch {
				return;
			}
			if (event.type === "extension_ui_request") {
				void answerDialog(ctx, event, result.agent, run.worktree).then((reply) => {
					if (reply) send({ type: "extension_ui_response", id: event.id, ...reply });
				});
			} else if (event.type === "response" && event.command === "prompt" && !started) {
				// The mode is set: now the task.
				started = true;
				send({ type: "prompt", message: `Task: ${result.task}${where}` });
			} else if (event.type === "response" && event.command === "prompt" && event.success === false) {
				// The task itself refused (no model, no key): no run will ever end.
				result.stopReason = "error";
				result.errorMessage = event.error ?? "Pi refused the task";
				end();
			} else if (event.type === "agent_start") {
				// At work again: a compaction in the middle of its run must not end it.
				clearTimeout(ending);
				ending = undefined;
			} else if (event.type === "compaction_start") {
				clearTimeout(ending);
			} else if (event.type === "compaction_end" && ending) {
				ending = setTimeout(end, 3000);
			} else if (event.type === "message_end") {
				const msg = event.message;
				if (msg?.role !== "user" && msg?.role !== "assistant" && msg?.role !== "toolResult") return;
				recordMessage(result, msg);
				onResult(result);
			} else if (event.type === "agent_settled" && started) {
				// Not agent_end: Pi may still try again by itself. After an error, the role's next model may take the
				// task up again (pier-models): a moment for its run to start.
				if (result.stopReason === "error") ending = setTimeout(end, 3000);
				else end();
			}
		};

		try {
			const planted = plantedProgram(run.cwd);
			if (planted) throw new Error(`${run.cwd} holds ${planted}, which Windows would run instead of the real one: the agent was not started`);
			proc = spawn(inv.command, inv.args, { cwd: run.cwd, env: { ...process.env, PIER_AGENT: "1" }, shell: false, windowsHide: true, stdio: ["pipe", "pipe", "pipe"] });
		} catch (e) {
			finish(null, e instanceof Error ? e : new Error(String(e)));
			return;
		}
		// Decoded as a stream: a letter with an accent may come in two pieces.
		proc.stdout?.setEncoding("utf8");
		proc.stderr?.setEncoding("utf8");
		proc.stdout?.on("data", (data) => {
			const lines = data.toString().split("\n");
			lines[0] = buffer + lines[0];
			buffer = lines.pop() ?? "";
			for (const l of lines) onLine(l);
		});
		proc.stderr?.on("data", (data) => {
			result.stderr = (result.stderr + data).slice(-STDERR_CAP);
		});
		proc.on("close", (code) => {
			if (buffer.trim()) onLine(buffer);
			finish(code);
		});
		proc.on("error", (e) => finish(null, e));
		if (signal) {
			if (signal.aborted) onAbort();
			else signal.addEventListener("abort", onAbort, { once: true });
		}
		// The conversation's permission mode first (a command, not a turn of the model).
		send({ type: "prompt", message: `/pier-mode ${pierMode()}` });
		modeListeners().add(onMode);
	});
}

async function runAgent(
	ctx: any,
	run: Run,
	agentName: string,
	task: string,
	step: number | undefined,
	signal: AbortSignal | undefined,
	onResult: (r: SingleResult) => void,
): Promise<SingleResult> {
	// Its worktree is made already: shown with it, so the user can discard it.
	if (signal?.aborted) return { ...unstarted(agentName, task, step, "aborted", "Stopped before it started"), worktree: run.worktree };
	const agent = run.agent;
	if (!agent) {
		const names = run.available.map((a) => `"${a.name}"`).join(", ") || "none";
		return unstarted(agentName, task, step, "failed", `Unknown agent "${agentName}". Agents: ${names}.`);
	}
	const approvals = process.env.PIER_APPROVALS_EXTENSION;
	if (!approvals || !fs.existsSync(approvals)) {
		// No agent without supervision.
		return unstarted(agentName, task, step, "failed", "Pier's approval extension was not found: the agent was not started.");
	}

	const { args, model, promptDir } = await agentArgs(agent, run.defaults, approvals);
	const result: SingleResult = {
		agent: agentName,
		agentSource: agent.source,
		task,
		status: "running",
		exitCode: null,
		messages: [],
		stderr: "",
		usage: emptyUsage(),
		model,
		step,
		worktree: run.worktree,
	};
	onResult(result);
	try {
		setStatus(result, await drive(ctx, run, result, args, signal, onResult));
		return result;
	} finally {
		if (promptDir) fs.promises.rm(promptDir, { recursive: true, force: true }).catch(() => {});
	}
}

const TaskItem = Type.Object({
	agent: Type.String({ description: "Name of the agent to invoke" }),
	task: Type.String({ description: "Task to delegate to the agent" }),
	cwd: Type.Optional(Type.String({ description: "Working directory for the agent process" })),
});

const ChainItem = Type.Object({
	agent: Type.String({ description: "Name of the agent to invoke" }),
	task: Type.String({ description: "Task with optional {previous} placeholder for prior output" }),
	cwd: Type.Optional(Type.String({ description: "Working directory for the agent process" })),
});

const Params = Type.Object({
	agent: Type.Optional(Type.String({ description: "Name of the agent to invoke (for single mode)" })),
	task: Type.Optional(Type.String({ description: "Task to delegate (for single mode)" })),
	tasks: Type.Optional(
		Type.Array(TaskItem, {
			description:
				"Array of {agent, task} for parallel execution. Agents that can write each work in a git worktree of their own; the user merges what they did.",
		}),
	),
	chain: Type.Optional(Type.Array(ChainItem, { description: "Array of {agent, task} for sequential execution" })),
	agentScope: Type.Optional(
		Type.Union([Type.Literal("user"), Type.Literal("project"), Type.Literal("both")], {
			description: 'Which agents: "user" (Pier\'s and the user\'s, the default), "project" or "both" (with the project\'s .pi/agents).',
		}),
	),
	cwd: Type.Optional(Type.String({ description: "Working directory for the agent process (single mode)" })),
});

/** `pier/<name>` when Pier's roles give this agent a model (roles.json, as Pier's models extension reads it). */
function pierRole(name: string): string | undefined {
	const file = process.env.PIER_ROLES || path.join(process.env.APPDATA || os.tmpdir(), "pier", "roles.json");
	try {
		const roles = JSON.parse(fs.readFileSync(file, "utf8").replace(/^\uFEFF/, "")).roles ?? {};
		return ["scout", "planner", "worker", "reviewer"].includes(name) && roles[name]?.length ? `pier/${name}` : undefined;
	} catch {
		return undefined;
	}
}

/** Whether the user trusts the project in `folder`, this one or one above it. Pi's own answer is also yes for one it has
 *  nothing to guard in, and it does not guard `.pi/agents`: only a saved decision, or its setting to trust every project,
 *  counts here. */
function userTrusts(ctx: any, folder: string): boolean {
	if (!ctx.isProjectTrusted()) return false;
	const settings = SettingsManager.create(ctx.cwd, getAgentDir(), { projectTrusted: false });
	const saved = new ProjectTrustStore(getAgentDir());
	if (saved.get(ctx.cwd) === false) return false;
	return saved.get(folder) ?? settings.getDefaultProjectTrust() === "always";
}

/** The project's own agents are the repository's words: they ask, unless the user trusts it. */
async function projectAgentsAllowed(ctx: any, runs: Run[]): Promise<boolean> {
	const fromProject = runs.map((r) => r.agent).filter((a): a is AgentConfig => a?.source === "project");
	if (fromProject.length === 0) return true;
	const own = projectAgentsDir(ctx.cwd);
	const trusted = own && userTrusts(ctx, path.resolve(own, "../..")) ? fs.realpathSync(own) : undefined;
	const asked = fromProject.filter((a) => !trusted || fs.realpathSync(path.dirname(a.filePath)) !== trusted);
	if (asked.length === 0) return true;
	if (!ctx.hasUI) return false;
	return ctx.ui.confirm(
		"Run the project's own agents?",
		`${asked.map((a) => `- ${a.name}: ${a.filePath}`).join("\n")}\n\nThey are written by the repository: only for one you trust.`,
	);
}

interface Task {
	agent: string;
	task: string;
	cwd?: string;
}

type Update = ((partial: any) => void) | undefined;

/** What the tool returns, or shows meanwhile: the text for the model, the agents for Pier. */
function answer(mode: Details["mode"], results: SingleResult[], text: string, isError = results.some(failed)) {
	return { content: [{ type: "text" as const, text }], details: { mode, results, isError }, isError, usage: spent(results) };
}

async function runChain(ctx: any, steps: Task[], runs: Run[], signal: AbortSignal | undefined, onUpdate: Update) {
	const results: SingleResult[] = [];
	let previous = "";
	for (const [i, s] of steps.entries()) {
		const r = await runAgent(ctx, runs[i], s.agent, s.task.replace(/\{previous\}/g, () => previous), i + 1, signal, (now) =>
			onUpdate?.(answer("chain", [...results, now], finalOutput(now.messages) || "(running...)")),
		);
		results.push(r);
		if (failed(r)) return answer("chain", results, capped(`Chain stopped at step ${i + 1} (${s.agent}): ${resultOutput(r)}`));
		previous = finalOutput(r.messages);
	}
	return answer("chain", results, capped(previous || "(no output)"));
}

async function runParallel(ctx: any, tasks: Task[], runs: Run[], signal: AbortSignal | undefined, onUpdate: Update) {
	if (tasks.length > MAX_PARALLEL_TASKS) {
		return answer("parallel", [], `Too many parallel tasks (${tasks.length}); at most ${MAX_PARALLEL_TASKS}.`, true);
	}
	const all: SingleResult[] = tasks.map((t) => unstarted(t.agent, t.task, undefined, "pending"));
	const emit = () => {
		const running = all.filter((r) => r.status === "running").length;
		const pending = all.filter((r) => r.status === "pending").length;
		const done = all.length - running - pending;
		onUpdate?.(answer("parallel", [...all], `Parallel: ${done}/${all.length} done, ${running} running, ${pending} waiting...`));
	};
	// Writers get their worktrees before any starts: a failure to make one is known up front.
	for (let i = 0; i < tasks.length; i++) {
		const agent = runs[i].agent;
		const writes = agent !== undefined && (!agent.tools || agent.tools.some((t) => WRITERS.has(t)));
		if (!writes || signal?.aborted) continue;
		const made = await newWorktree(runs[i].cwd, tasks[i].agent, i);
		if (made) {
			runs[i] = { ...runs[i], cwd: made.cwd, worktree: made.worktree };
			all[i].worktree = made.worktree;
		}
	}
	emit();
	const results = await mapLimited(tasks, MAX_CONCURRENCY, async (t, i) => {
		const r = await runAgent(ctx, runs[i], t.agent, t.task, undefined, signal, (now) => {
			all[i] = now;
			emit();
		});
		if (r.worktree && (await removedUnused(r.worktree))) r.worktree = undefined;
		all[i] = r;
		emit();
		return r;
	});
	const ok = results.filter((r) => !failed(r)).length;
	const parts = results.map((r) => {
		const where = r.worktree ? ` (its changes are only in ${r.worktree.path} until the user merges them in Pier)` : "";
		return `### [${r.agent}] ${r.status}${where}\n\n${capped(resultOutput(r), Math.floor(OUTPUT_CAP / results.length))}`;
	});
	return answer("parallel", results, `Parallel: ${ok}/${results.length} succeeded\n\n${parts.join("\n\n---\n\n")}`);
}

async function runSingle(ctx: any, t: Task, run: Run, signal: AbortSignal | undefined, onUpdate: Update) {
	const r = await runAgent(ctx, run, t.agent, t.task, undefined, signal, (now) =>
		onUpdate?.(answer("single", [now], finalOutput(now.messages) || "(running...)")),
	);
	const text = failed(r) ? `Agent ${r.stopReason || r.status}: ${resultOutput(r)}` : finalOutput(r.messages) || "(no output)";
	return answer("single", [r], capped(text));
}

export default function (pi: ExtensionAPI) {
	pi.registerTool({
		name: "subagent",
		label: "Agents",
		description: [
			"Delegate tasks to agents, each a separate Pi with a context of its own.",
			"Modes: single (agent + task), parallel (tasks array), chain (sequential, {previous} is the prior output).",
			"Built-in agents: scout (finds what matters, reads only), planner (plans, reads only), worker (does a task, every tool), reviewer (reviews, reads only);",
			`the user's own in ${path.join(getAgentDir(), "agents")} too.`,
			"In parallel, agents that can write each work in a git worktree of their own, so they never write over each other; the user reviews and merges each.",
		].join(" "),
		parameters: Params,

		async execute(_id, params, signal, onUpdate, ctx) {
			const scope: Scope = params.agentScope ?? "user";
			const defaults = { model: ctx.model ? `${ctx.model.provider}/${ctx.model.id}` : undefined, thinking: ctx.thinkingLevel };
			const resolve = (t: Task): Run => {
				const cwd = path.resolve(ctx.cwd, t.cwd ?? ".");
				const available = discover(cwd, scope);
				return { defaults, agent: available.find((a) => a.name === t.agent), available, cwd };
			};
			const chain: Task[] = params.chain ?? [];
			const tasks: Task[] = params.tasks ?? [];
			const single = params.agent && params.task ? [{ agent: params.agent, task: params.task, cwd: params.cwd }] : [];
			const given = [chain, tasks, single].filter((list) => list.length > 0);
			if (given.length !== 1) {
				const names = discover(ctx.cwd, scope).map((a) => a.name).join(", ") || "none";
				return answer("single", [], `Give exactly one mode. Agents: ${names}`, true);
			}
			const mode: Details["mode"] = chain.length > 0 ? "chain" : tasks.length > 0 ? "parallel" : "single";
			const runs = given[0].map(resolve);
			if (!(await projectAgentsAllowed(ctx, runs))) return answer(mode, [], "Not run: the project's agents were not approved.");
			if (mode === "chain") return runChain(ctx, chain, runs, signal, onUpdate);
			if (mode === "parallel") return runParallel(ctx, tasks, runs, signal, onUpdate);
			return runSingle(ctx, single[0], runs[0], signal, onUpdate);
		},
	});
}

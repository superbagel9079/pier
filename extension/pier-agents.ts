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
import { CONFIG_DIR_NAME, type ExtensionAPI, getAgentDir, parseFrontmatter } from "@earendil-works/pi-coding-agent";
import { Type } from "typebox";

const MAX_PARALLEL_TASKS = 8;
const MAX_CONCURRENCY = 4;
const OUTPUT_CAP = 50 * 1024;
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
function discover(cwd: string, scope: Scope): { agents: AgentConfig[]; projectDir: string | null } {
	const map = new Map<string, AgentConfig>();
	const projectDir = projectAgentsDir(cwd);
	if (scope !== "project") {
		for (const a of BUILT_IN) map.set(a.name, a);
		for (const a of agentsIn(path.join(getAgentDir(), "agents"), "user")) map.set(a.name, a);
	}
	if (scope !== "user" && projectDir) for (const a of agentsIn(projectDir, "project")) map.set(a.name, a);
	return { agents: [...map.values()], projectDir };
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

function capped(text: string): string {
	if (Buffer.byteLength(text, "utf8") <= OUTPUT_CAP) return text;
	let cut = text.slice(0, OUTPUT_CAP);
	while (Buffer.byteLength(cut, "utf8") > OUTPUT_CAP) cut = cut.slice(0, -1);
	return `${cut}\n\n[Output cut: the rest is in the tool's details.]`;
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

function unstarted(agent: string, task: string, step: number | undefined, status: Status, errorMessage?: string): SingleResult {
	return { agent, agentSource: "unknown", task, status, exitCode: null, messages: [], stderr: "", usage: emptyUsage(), errorMessage, step };
}

/** How to start another Pi: the same runtime and script as this one. */
function piInvocation(args: string[]): { command: string; args: string[] } {
	const script = process.argv[1];
	const virtual = script !== undefined && (script.startsWith("/$bunfs/root/") || /^[A-Za-z]:[\\/]~BUN[\\/]root[\\/]/.test(script));
	if (script && !virtual && fs.existsSync(script)) return { command: process.execPath, args: [script, ...args] };
	const exe = path.basename(process.execPath).toLowerCase();
	if (!/^(node|bun)(\.exe)?$/.test(exe)) return { command: process.execPath, args };
	return { command: "pi", args };
}

function git(cwd: string, args: string[]): Promise<string> {
	return new Promise((resolve, reject) => {
		execFile("git", args, { cwd, windowsHide: true, env: { ...process.env, GIT_TERMINAL_PROMPT: "0" } }, (err, stdout, stderr) => {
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
		return { worktree: { path: dir, branch, base, repo }, cwd: inside && !inside.startsWith("..") ? path.join(dir, inside) : dir };
	}
	return undefined;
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

	const args = ["--mode", "rpc", "--no-session", "-e", approvals];
	// Pier's accounts and roles: the agent's role has a model of its own (pier/worker…), with the next when one runs out.
	const models = process.env.PIER_MODELS_EXTENSION;
	if (models && fs.existsSync(models)) args.push("-e", models);
	const role = models ? pierRole(agent.name) : undefined;
	const model = agent.model ?? role ?? run.defaults.model;
	if (model) args.push("--model", model);
	if (!agent.model && run.defaults.thinking) args.push("--thinking", run.defaults.thinking);
	if (agent.tools?.length) args.push("--tools", agent.tools.join(","));
	let promptDir: string | undefined;
	if (agent.systemPrompt.trim()) {
		promptDir = await fs.promises.mkdtemp(path.join(os.tmpdir(), "pier-agent-"));
		const file = path.join(promptDir, `prompt-${agent.name.replace(/[^\w.-]+/g, "_")}.md`);
		await fs.promises.writeFile(file, agent.systemPrompt, { encoding: "utf-8", mode: 0o600 });
		args.push("--append-system-prompt", file);
	}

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

	const where = run.worktree
		? `\n\n(You work in a git worktree of your own, on branch ${run.worktree.branch}: a copy of the repository at its last commit, so changes not yet committed in the main folder are not here. Other agents work at the same time in their own copies. Leave your changes uncommitted: Pier shows them to the user, who merges them.)`
		: "";

	try {
		const outcome = await new Promise<{ code: number | null; error?: Error; aborted: boolean }>((resolve) => {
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
				signal?.removeEventListener("abort", onAbort);
				resolve({ code, error, aborted });
			};
			const onAbort = () => {
				aborted = true;
				send({ type: "abort" });
				setTimeout(stop, 3000);
			};

			// The agent's dialogs, asked in this conversation: its approvals come to Pier with its name on them.
			const answerUi = async (req: any) => {
				const reply = (fields: object) => send({ type: "extension_ui_response", id: req.id, ...fields });
				if (req.method === "confirm") {
					if (!ctx.hasUI) return reply({ confirmed: false });
					let message = req.message ?? "";
					try {
						const envelope = JSON.parse(message);
						if (envelope && typeof envelope === "object" && "pier" in envelope) {
							message = JSON.stringify({ ...envelope, agent: agentName, worktree: run.worktree?.branch ?? null });
						}
					} catch {
						message = `${agentName}: ${message}`;
					}
					const ok = await ctx.ui.confirm(`${agentName}: ${req.title ?? "Allow?"}`, message, { timeout: req.timeout });
					return reply({ confirmed: ok === true });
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
					return;
				}
				if (req.method === "select" || req.method === "input" || req.method === "editor") reply({ cancelled: true });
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
					void answerUi(event);
				} else if (event.type === "response" && event.command === "prompt" && !started) {
					// The mode is set: now the task.
					started = true;
					send({ type: "prompt", message: `Task: ${task}${where}` });
				} else if (event.type === "response" && event.command === "prompt" && event.success === false) {
					// The task itself refused (no model, no key): no run will ever end.
					result.stopReason = "error";
					result.errorMessage = event.error ?? "Pi refused the task";
					end();
				} else if (event.type === "agent_start" || event.type === "compaction_start") {
					clearTimeout(ending);
				} else if (event.type === "compaction_end" && ending) {
					ending = setTimeout(end, 3000);
				} else if (event.type === "message_end") {
					const msg = event.message;
					if (msg?.role !== "user" && msg?.role !== "assistant" && msg?.role !== "toolResult") return;
					result.messages.push(msg);
					if (msg.role === "assistant") {
						const u = msg.usage ?? {};
						result.usage.turns++;
						result.usage.input += u.input ?? 0;
						result.usage.output += u.output ?? 0;
						result.usage.cacheRead += u.cacheRead ?? 0;
						result.usage.cacheWrite += u.cacheWrite ?? 0;
						result.usage.cost += u.cost?.total ?? 0;
						result.usage.contextTokens = u.totalTokens ?? result.usage.contextTokens;
						// The model that wrote it: under a role's model (pier/worker), the one it picked.
						if (msg.provider && msg.model) result.model = `${msg.provider}/${msg.model}`;
						else result.model ||= msg.model;
						result.stopReason = msg.stopReason;
						result.errorMessage = msg.errorMessage;
					}
					onResult(result);
				} else if (event.type === "agent_settled" && started) {
					// Not agent_end: Pi may still try again by itself. After an error, the role's next model may take the
					// task up again (pier-models): a moment for its run to start.
					if (result.stopReason === "error") ending = setTimeout(end, 3000);
					else end();
				}
			};

			try {
				proc = spawn(inv.command, inv.args, { cwd: run.cwd, shell: false, windowsHide: true, stdio: ["pipe", "pipe", "pipe"] });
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
				result.stderr += data.toString();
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
		});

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

export default function (pi: ExtensionAPI) {
	pi.on("tool_result", (event) => {
		if (event.toolName !== "subagent") return;
		if ((event.details as Details | undefined)?.isError) return { isError: true };
	});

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
			const defaults = { model: ctx.model ? `${ctx.model.provider}/${ctx.model.id}` : undefined, thinking: (ctx as any).thinkingLevel };
			const found = discover(ctx.cwd, scope);
			const resolve = (name: string, cwd?: string): Run => {
				const dir = path.resolve(ctx.cwd, cwd ?? ".");
				const there = discover(dir, scope);
				return { defaults, agent: there.agents.find((a) => a.name === name), available: there.agents, cwd: dir };
			};
			const details = (mode: Details["mode"], forceError = false) => (results: SingleResult[]): Details => ({
				mode,
				results,
				isError: forceError || results.some(failed),
			});
			const hasChain = (params.chain?.length ?? 0) > 0;
			const hasTasks = (params.tasks?.length ?? 0) > 0;
			const hasSingle = Boolean(params.agent && params.task);
			const names = () => found.agents.map((a) => a.name).join(", ") || "none";
			if (Number(hasChain) + Number(hasTasks) + Number(hasSingle) !== 1) {
				return { content: [{ type: "text", text: `Give exactly one mode. Agents: ${names()}` }], details: details("single", true)([]) };
			}
			const mode: Details["mode"] = hasChain ? "chain" : hasTasks ? "parallel" : "single";
			const runs = hasChain
				? params.chain!.map((s) => resolve(s.agent, s.cwd))
				: hasTasks
					? params.tasks!.map((t) => resolve(t.agent, t.cwd))
					: [resolve(params.agent!, params.cwd)];

			// The project's own agents are the repository's words: asked once, unless it is trusted.
			if (scope !== "user") {
				const fromProject = runs.map((r) => r.agent).filter((a): a is AgentConfig => a?.source === "project");
				const trusted = (ctx as any).isProjectTrusted?.() && found.projectDir ? fs.realpathSync(found.projectDir) : undefined;
				const asked = fromProject.filter((a) => !trusted || fs.realpathSync(path.dirname(a.filePath)) !== trusted);
				if (asked.length > 0) {
					const ok = ctx.hasUI
						? await ctx.ui.confirm(
								"Run the project's own agents?",
								`${asked.map((a) => `- ${a.name}: ${a.filePath}`).join("\n")}\n\nThey are written by the repository: only for one you trust.`,
							)
						: false;
					if (!ok) return { content: [{ type: "text", text: "Not run: the project's agents were not approved." }], details: details(mode)([]) };
				}
			}

			if (hasChain) {
				const results: SingleResult[] = [];
				let previous = "";
				for (let i = 0; i < params.chain!.length; i++) {
					const s = params.chain![i];
					const r = await runAgent(ctx, runs[i], s.agent, s.task.replace(/\{previous\}/g, () => previous), i + 1, signal, (cur) =>
						onUpdate?.({ content: [{ type: "text", text: finalOutput(cur.messages) || "(running...)" }], details: details("chain")([...results, cur]) }),
					);
					results.push(r);
					if (failed(r)) {
						return {
							content: [{ type: "text", text: capped(`Chain stopped at step ${i + 1} (${s.agent}): ${resultOutput(r)}`) }],
							details: details("chain")(results),
						};
					}
					previous = finalOutput(r.messages);
				}
				return { content: [{ type: "text", text: capped(finalOutput(results[results.length - 1].messages) || "(no output)") }], details: details("chain")(results) };
			}

			if (hasTasks) {
				const tasks = params.tasks!;
				if (tasks.length > MAX_PARALLEL_TASKS) {
					return { content: [{ type: "text", text: `Too many parallel tasks (${tasks.length}); at most ${MAX_PARALLEL_TASKS}.` }], details: details("parallel", true)([]) };
				}
				const all: SingleResult[] = tasks.map((t) => unstarted(t.agent, t.task, undefined, "pending"));
				for (const r of all) r.status = "pending";
				const emit = () => {
					const running = all.filter((r) => r.status === "running").length;
					const pending = all.filter((r) => r.status === "pending").length;
					onUpdate?.({
						content: [{ type: "text", text: `Parallel: ${all.length - running - pending}/${all.length} done, ${running} running, ${pending} waiting...` }],
						details: details("parallel")([...all]),
					});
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
					const r = await runAgent(ctx, runs[i], t.agent, t.task, undefined, signal, (cur) => {
						all[i] = cur;
						emit();
					});
					all[i] = r;
					emit();
					return r;
				});
				const ok = results.filter((r) => !failed(r)).length;
				const parts = results.map((r) => {
					const where = r.worktree ? ` (its changes are on branch ${r.worktree.branch}, for the user to merge)` : "";
					return `### [${r.agent}] ${r.status}${where}\n\n${capped(resultOutput(r))}`;
				});
				return { content: [{ type: "text", text: `Parallel: ${ok}/${results.length} succeeded\n\n${parts.join("\n\n---\n\n")}` }], details: details("parallel")(results) };
			}

			const r = await runAgent(ctx, runs[0], params.agent!, params.task!, undefined, signal, (cur) =>
				onUpdate?.({ content: [{ type: "text", text: finalOutput(cur.messages) || "(running...)" }], details: details("single")([cur]) }),
			);
			const text = failed(r) ? `Agent ${r.stopReason || r.status}: ${resultOutput(r)}` : finalOutput(r.messages) || "(no output)";
			return { content: [{ type: "text", text: capped(text) }], details: details("single")([r]) };
		},
	});
}

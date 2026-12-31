// Pier's Pi extension: every tool call that is not a genuine built-in read-only tool waits for an approval in Pier.
// Embedded in the Pier binary and loaded with `-e`; Pier only reports "Supervised" while this extension is active.

import { execFile } from "node:child_process";
import { appendFileSync, existsSync, lstatSync, mkdirSync, readdirSync, readFileSync, realpathSync, rmSync, statSync } from "node:fs";
import { readdir, readlink } from "node:fs/promises";
import { homedir } from "node:os";
import { basename, dirname, isAbsolute, join, relative, resolve, toNamespacedPath } from "node:path";
import { fileURLToPath } from "node:url";

// Built-in tools that only read. Skipped only when they are still Pi's own (an extension can replace one by name).
const READ_ONLY = new Set(["read", "grep", "find", "ls"]);
// Tools of Pier's browser (its `pier-browser` MCP server) that only look at the page: they change nothing, here or
// on the site, so they run without asking. Clicking, typing and opening pages still ask.
const BROWSER_READS = new Set([
	"browser_snapshot",
	"browser_take_screenshot",
	"browser_console_messages",
	"browser_network_requests",
	"browser_wait_for",
]);
// Those that only do on the page what a user's hand does: the user may allow them for a site (Pier decides). Not a script,
// nor a file sent: these ask each time.
const BROWSER_GESTURES = new Set([
	"browser_navigate",
	"browser_navigate_back",
	"browser_click",
	"browser_type",
	"browser_fill_form",
	"browser_press_key",
	"browser_select_option",
	"browser_hover",
	"browser_drag",
	"browser_handle_dialog",
	"browser_resize",
	"browser_emulate_media",
	"browser_steps",
]);
// Shell tools: their paths can only be guessed from the command text.
const SHELLS = new Set(["bash", "powershell"]);
// Pi auto-resolves the dialog to "not confirmed" after this; Pier shows the countdown. Pier's setting, passed in the
// environment. Without one Pi waits as long as it takes.
const TIMEOUT_MS = approvalTimeout(process.env.PIER_APPROVAL_TIMEOUT_MS);
// Pier refuses a request one second before Pi's own timeout (EXPIRY_MARGIN in session/transcript/approvals.rs), and its
// answer takes a moment to come: a "no" this close to the timeout is nobody's answer.
const EXPIRY_MARGIN_MS = 1500;
const NO_ANSWER = "The user did not answer in time. This is not a refusal: do not work around it, say what you need and stop.";
// Version of the structured JSON dialog message Pier reads.
const ENVELOPE_VERSION = 1;
// Shell paths that are not files the agent writes to.
const HARMLESS = new Set(["/dev/null", "nul", "NUL", "$null"]);
// Bigger files get no preview (they may be binary, and the dialog must stay responsive).
const PREVIEW_MAX_BYTES = 2_000_000;
// Pi's whole-file diff is synchronous and slow on large rewrites: past this many lines on either side, write gets
// no preview and edit is previewed around its changes only.
const DIFF_MAX_FILE_LINES = 2000;
// A longer diff of a written file (a whole program on one line) is not saved in the conversation.
const WRITTEN_MAX = 256 * 1024;
// A longer diff is cut, and says so: the rest is not shown, never silently dropped.
const PREVIEW_MAX_LINES = 3000;
// Permission modes set by Pier with `/pier-mode <key>`; the label is the status Pier shows and reads back.
// supervised: writes and runs ask. accept-edits: write/edit inside the folder pass. plan: writes and runs are refused.
const MODES: Record<string, string> = { supervised: "Supervised", "accept-edits": "Accept edits", plan: "Plan" };
// Read-only commands allowed while the allowlist file does not exist; keep in sync with `allowlist::DEFAULTS`.
// `git branch` is left out: with arguments it deletes.
const DEFAULT_ALLOWED = ["ls", "dir", "pwd", "git status", "git diff", "git log", "git show", "Get-ChildItem", "Get-Location"];
// Any of these makes a command more than one simple command (chaining, pipes, redirections, substitutions,
// variables, PowerShell subexpressions and escapes): it then always asks, whatever the allowlist says. `isAllowed` cuts
// at `&&` first.
const SHELL_META = /[;&|<>`$()%!{}\r\n]/;
// Reasons shown as a red badge; a command with one is never allowed by the allowlist. A hint, not a guarantee.
// Checked with Unicode dashes replaced by `-`, since PowerShell accepts them in parameter names.
const RISKS: [RegExp, string][] = [
	[/\brm\b[^\n]*\s(-[a-zA-Z]*[rR][a-zA-Z]*|--recursive)\b|\bRemove-Item\b[^\n]*-Recurse|\b(del|erase|rd|rmdir)\b[^\n]*\/[sS]\b/i, "deletes recursively"],
	[/\b(curl|wget|iwr|Invoke-WebRequest|irm|Invoke-RestMethod)\b[^\n]*\|\s*(sh|bash|zsh|pwsh|powershell|iex|python|node)\b|\b(iex|Invoke-Expression)\b/i, "runs downloaded or generated code"],
	[/\bgit\s+push\b[^\n]*(--force\b|\s-f\b|--force-with-lease\b|\s\+\S)|\bgit\s+reset\s+--hard\b|\bgit\s+clean\b[^\n]*-[a-zA-Z]*f/i, "rewrites or discards git history"],
	[/[​-‏‪-‮⁠-⁤⁦-⁩﻿]/, "hidden or direction-changing characters: what runs may differ from what you read"],
	[/\b(sudo|runas|doas)\b|\bStart-Process\b[^\n]*-Verb\s+RunAs/i, "elevated"],
	// git takes any unambiguous start of a long option: `--outp=x` is `--output=x`.
	[/--output\b|(?:^|\s)--ou(?:t(?:p(?:ut?)?)?)?(?=[=\s]|$)|\bdd\s+[^\n]*\bof=|\b(mkfs|format)\b/i, "writes to a file or a disk"],
	[/\b(shutdown|Restart-Computer|Stop-Computer|reboot)\b/i, "stops the machine"],
	// An option naming a program to run: `git grep -O<prog>` (grouped as `-iO<prog>`, or `--op…`, git's abbreviation
	// of --open-files-in-pager) runs it on the files found; go's -toolexec, -vettool and -exec, cargo's --config (a
	// runner or a wrapper), npm's --script-shell and find's -exec run what they name.
	[/\b[gG][iI][tT]\b[^\n]*\sgrep\b[^\n]*\s(-[a-zA-Z]*O|--op)|\s--?(toolexec|vettool|exec|execdir|script-shell)\b|\s--config\b/, "runs a program its arguments name"],
];
// Same set as Pi's own path normalization.
const UNICODE_SPACES = /[  -​  　﻿]/g;

/** The approval timeout in ms from Pier's setting; undefined, Pi waits for the user, for 0 or anything unreadable. */
export function approvalTimeout(raw: string | undefined): number | undefined {
	const ms = Number(raw);
	return Number.isFinite(ms) && ms > 0 ? ms : undefined;
}

function home(): string {
	return process.env.USERPROFILE ?? process.env.HOME ?? homedir();
}

/** What the user reads to decide, never cut so a harmless start cannot hide the end. Only a write/edit with its
 *  diff shown gets the path alone; any other tool shows all its arguments. */
function detail(toolName: string, input: Record<string, unknown>, hasDiff: boolean): string {
	if (SHELLS.has(toolName) && typeof input.command === "string") return input.command;
	if ((toolName === "write" || toolName === "edit") && hasDiff && typeof input.path === "string") return input.path;
	if (toolName === "make_document") return `${input.path} from ${input.from}`;
	const m = /^mcp__pier[-_]browser__browser_(.+)$/.exec(toolName);
	const said = m && (m[1] === "steps" ? stepsInWords(input) : gestureInWords(m[1], input));
	if (said) return said;
	return JSON.stringify(input, null, 2);
}

/** A gesture in the browser, in a few words; null when there is more in it than they would say. */
function gestureInWords(what: string, input: Record<string, any>): string | null {
	const { target, element, text, url, key, submit, enter, do: _do, ...more } = input;
	if (Object.keys(more).length || [target, element, text, url, key].some((v) => v !== undefined && typeof v !== "string")) return null;
	const on = element ? `${element} (${target})` : target;
	if (what === "navigate" || what === "open") return url ?? text ?? null;
	if (what === "press_key" || what === "press") return key ?? text ?? null;
	if (what === "type") return on && text !== undefined ? `${JSON.stringify(text)} in ${on}${submit || enter ? ", then Enter" : ""}` : null;
	if (what === "select") return on && text !== undefined ? `${JSON.stringify(text)} in ${on}` : null;
	if (what === "wait") return text ?? null;
	return ["click", "hover", "check", "uncheck"].includes(what) && on && text === undefined ? on : null;
}

/** `browser_steps`, a line each; null when one is not understood. */
function stepsInWords(input: Record<string, any>): string | null {
	const { steps, ...more } = input;
	if (!Array.isArray(steps) || !steps.length || Object.keys(more).length) return null;
	const lines = steps.map((s) => (s && typeof s.do === "string" ? gestureInWords(s.do, s) : null));
	return lines.some((l) => l === null) ? null : lines.map((l, i) => `${i + 1}. ${steps[i].do} ${l}`).join("\n");
}

/** UNC shares and device paths (`\\server\x`, `\\.\pipe\x`, `//server/x`, and the mixed `/\server\x`, `\/server/x`
 *  Windows reads the same way). Never touched on disk: probing one makes Windows connect to the share (and may send
 *  the user's credentials) before the user has decided. */
function isNetworkPath(p: string): boolean {
	return /^[\\/]{2}/.test(p);
}

/** `p` as other tools may take it: with home variables (shells), plain spaces and no `@` (older Pi). */
function normalize(p: string): string {
	const n = p.trim().replace(UNICODE_SPACES, " ").replace(/^@/, "");
	return asWritten(n.replace(/^(\$HOME|\$\{HOME\}|\$env:USERPROFILE|\$env:HOME|%USERPROFILE%|%HOME%)(?=$|[\\/])/i, "~"));
}

/** Where Pi's `write` goes: Pi's own normalizePath (dist/utils/paths.js). Not a letter more is changed: a name with a
 *  no-break space is another file. */
function asWritten(n: string): string {
	const drive = /^\/(?:mnt\/|cygdrive\/)?([a-zA-Z])(\/.*)?$/.exec(n); // Git Bash, MSYS, Cygwin, WSL
	// Like Pi: a path with a backslash is not a POSIX drive path (`/c/x\y` stays as is for Pi too).
	if (drive && !n.startsWith("//") && !n.includes("\\")) n = `${drive[1].toUpperCase()}:${drive[2] ?? "/"}`;
	if (n === "~") return home();
	if (n.startsWith("~/") || n.startsWith("~\\")) return join(home(), n.slice(2));
	if (/^file:\/\//.test(n)) return fileURLToPath(n);
	return n;
}

/** The places `p` may name: what is asked and protected goes by both. */
const readings = (p: string) => [...new Set([asWritten(p), normalize(p)])];
const onNetwork = (cwd: string, p: string) => readings(p).some((r) => isNetworkPath(r) || isNetworkPath(resolve(cwd, r)));

/** Whether something is at `p`, a dangling link included (`existsSync` follows links and says no). */
const present = (p: string) => lstatSync(p, { throwIfNoEntry: false }) !== undefined;

/** Real location, following junctions and links through the part of the path that exists. Throws when a link
 *  there cannot be resolved (dangling): where it would write is unknown. Throws for a network path, checked again
 *  here once resolved, before anything touches the disk. */
function real(p: string): string {
	if (isNetworkPath(p)) throw new Error("network path, not probed");
	let head = p;
	const tail: string[] = [];
	while (!present(head)) {
		const parent = dirname(head);
		if (parent === head) return p;
		tail.unshift(basename(head));
		head = parent;
	}
	return join(realpathSync.native(head), ...tail);
}

function isOutside(cwd: string, target: string): boolean {
	if (onNetwork(cwd, target)) return true; // outside by definition, and not probed
	try {
		const base = real(resolve(cwd));
		return readings(target).some((r) => {
			// From the folder as it was opened, as the tools do: `..` of a junction is beside the junction.
			const rel = relative(base, real(resolve(cwd, r)));
			// Different drive or UNC share gives an absolute `rel`; a parent gives a leading "..".
			return rel === ".." || rel.startsWith("../") || rel.startsWith("..\\") || isAbsolute(rel);
		});
	} catch {
		return true; // a link that cannot be followed: treated as outside
	}
}

/** Words of a shell command that look like paths. A heuristic: a warning, never a guarantee. */
function shellPaths(command: string): string[] {
	return command
		.split(/[\s;|&<>()'"`=,]+/)
		.filter((w) => w && !HARMLESS.has(w))
		.filter(
			(w) =>
				w.startsWith("/") ||
				w.startsWith("\\") ||
				w.startsWith("~") ||
				w.startsWith("@") ||
				w.startsWith("file://") ||
				/^[a-zA-Z]:[\\/]/.test(w) ||
				/^(\$HOME|\$\{HOME\}|\$env:USERPROFILE|\$env:HOME|%USERPROFILE%|%HOME%)/i.test(w) ||
				w.split(/[\\/]/).includes(".."),
		);
}

/** `null` when the tool's targets cannot be checked at all. */
function outsideTargets(toolName: string, input: Record<string, unknown>, cwd: string): string[] | null {
	if (SHELLS.has(toolName) && typeof input.command === "string") {
		return shellPaths(input.command).filter((p) => isOutside(cwd, p));
	}
	// Only Pi's write/edit are known to act on `path`; another tool's `path` says nothing about what it does.
	if ((toolName === "write" || toolName === "edit") && typeof input.path === "string") {
		return isOutside(cwd, input.path) ? [input.path] : [];
	}
	// Pier's own: it writes `path`, from what `from` says.
	if (toolName === "make_document") return [input.from, input.path].filter((p): p is string => typeof p === "string" && isOutside(cwd, p));
	// Pier's agents: each agent judges "inside" by its own folder, so a folder the model picks moves that line.
	if (toolName === "subagent") {
		const steps = [input, ...(Array.isArray(input.tasks) ? input.tasks : []), ...(Array.isArray(input.chain) ? input.chain : [])];
		return steps.map((s: any) => s?.cwd).filter((d): d is string => typeof d === "string" && isOutside(cwd, d));
	}
	return null;
}

/** Why a shell command looks dangerous, one reason per pattern found. Paths are not involved: see `isProtected`. */
function risks(command: string): string[] {
	const plain = command.replace(/[‐-―−]/g, "-");
	return RISKS.filter(([re]) => re.test(plain)).map(([, why]) => why);
}

// Places whose content makes later commands run code (git config and hooks, Pi's project extensions and settings),
// and Pier's own lists: a write there always asks, even in Accept edits.
const PROTECTED_DIRS = new Set([".git", ".pi", ".agents", ".husky", ".githooks"]);
const PROTECTED_FILES = new Set([".gitattributes", ".gitmodules", ".gitconfig"]);
// At the folder's top, these would make it a bare git repository (HEAD and config are what git looks for), whose
// config runs code on the next `git status`. Pier also starts Pi with `safe.bareRepository=explicit`; this is the
// second lock. Files only: a `config/` folder is ordinary.
const ROOT_GIT_FILES = new Set(["head", "config", "packed-refs", "commondir", "gitdir"]);
// Git runs these by name from the folder `core.hooksPath` names, which may be any folder of the project; `git status`
// alone runs the first one.
const GIT_HOOKS = new Set(
	("post-index-change fsmonitor-watchman applypatch-msg pre-applypatch post-applypatch pre-commit pre-merge-commit prepare-commit-msg " +
		"commit-msg post-commit pre-rebase post-checkout post-merge pre-push reference-transaction pre-auto-gc post-rewrite sendemail-validate").split(" "),
);
// Programs Pi and its tools start by name: Windows looks for them in the folder first. Pier does not start Pi in a
// folder that holds one (`planted_program` in process.rs).
const PLANTED = /^(npx|npm|node|git|gh|glab|tea|pwsh|powershell|bash|where|taskkill|uv|uvx|bun|bunx|deno|docker|python|python3|py)\.(exe|com|cmd|bat)$/;

/** Whether `path` (as the agent wrote it) lands in a protected place. Windows ignores case, trailing dots and
 *  spaces, and `:stream` suffixes in names, so `.GIT.`, `.git::$INDEX_ALLOCATION` are `.git` too. `rootFiles`: also
 *  the names that make the folder's top a bare repository and those of git's hooks; false for a command's arguments,
 *  where `HEAD` is a revision far more often than a file. */
function isProtected(cwd: string, path: string, rootFiles = true): boolean {
	return readings(path).some((r) => isProtectedAt(cwd, r, rootFiles));
}

function isProtectedAt(cwd: string, path: string, rootFiles: boolean): boolean {
	let target: string;
	let base: string;
	try {
		base = real(resolve(cwd));
		target = real(resolve(cwd, path));
	} catch {
		return true; // a link that cannot be followed: where it writes is unknown
	}
	const clean = (n: string) => n.split(":")[0].replace(/[. ]+$/, "").toLowerCase();
	const names = target.split(/[\\/]/).map(clean);
	if (names.some((n) => PROTECTED_DIRS.has(n)) || PROTECTED_FILES.has(names.at(-1) ?? "")) return true;
	const rel = relative(base, target).split(/[\\/]/);
	if (rootFiles && rel.length === 1 && ROOT_GIT_FILES.has(clean(rel[0]))) return true;
	if (rootFiles && GIT_HOOKS.has(names.at(-1) ?? "")) return true;
	// In any folder for a written file: an agent may be started there.
	if ((rootFiles || rel.length === 1) && PLANTED.test(clean(rel.at(-1) ?? ""))) return true;
	const pierDir = dirname(allowlistPath()).toLowerCase();
	return target.toLowerCase().startsWith(pierDir + "\\") || target.toLowerCase().startsWith(pierDir + "/");
}

/** The allowlist file; `PIER_ALLOWLIST` points elsewhere (tests). */
function allowlistPath(): string {
	return process.env.PIER_ALLOWLIST ?? join(process.env.APPDATA ?? home(), "pier", "allowlist.json");
}

/** Allowed command prefixes, read at each call so an edit applies at once. A broken file allows nothing. */
function allowlist(): string[] {
	const file = allowlistPath();
	if (!existsSync(file)) return DEFAULT_ALLOWED;
	try {
		// A file saved by PowerShell 5.1 or Notepad may start with a byte order mark: Pier reads it the same way.
		const list = JSON.parse(readFileSync(file, "utf8").replace(/^\uFEFF/, "")).commands;
		return Array.isArray(list) ? list.filter((c: unknown) => typeof c === "string" && c.trim() !== "") : [];
	} catch {
		return [];
	}
}

const words = (command: string) => command.trim().split(/\s+/).filter(Boolean);

/** A single simple command, nothing risky in it, no path outside the folder: the only kind the allowlist may pass. */
function simpleAndInside(command: string, cwd: string): boolean {
	return !SHELL_META.test(command) && risks(command).length === 0 && !shellPaths(command).some((p) => isOutside(cwd, p));
}

/** An argument after an allowlisted prefix: plain characters only. No `\` (bash escapes such as `\/\/host`), no `:`
 *  (`-Path:\\host`, `FileSystem::`), no leading `/` and no `..`, even glued to an option (`-t../out`): anything else makes the command ask. */
function plainArgument(arg: string): boolean {
	return /^[A-Za-z0-9_.,+=@\/-]+$/.test(arg) && !arg.startsWith("/") && !/(^|\/|^-.*)\.\.(\/|$)/.test(arg);
}

/** Whether an argument names a protected place, alone or glued to an option: `-o=.git/hooks/x`, `-t.git/hooks`,
 *  `-rt.git/hooks`. Naming one to leave it out (`--exclude-dir=.git`) is fine. */
function protectedArgument(cwd: string, arg: string): boolean {
	if (/^--(exclude|ignore)[a-z-]*=/.test(arg)) return false;
	const letters = /^-([A-Za-z]+)/.exec(arg)?.[1].length ?? 0;
	const glued = Array.from({ length: letters }, (_, i) => arg.slice(i + 2));
	return [arg, ...arg.split("="), ...glued].some((p) => p !== "" && isProtected(cwd, p, false));
}

// Harmless alone, as each call has a shell of its own; before `&&` they can change what the next command does, or where:
// `cd sub && git status` runs the git config of `sub`, `printf -v PATH bin && git status` runs `bin/git`.
const CHANGES_NEXT = new Set((
	// All of bash's own commands but those that only print or test (echo, pwd, true, false, test); `time` is a keyword.
	". : alias bg bind break builtin caller cd command compgen complete compopt continue coproc declare dirs disown enable eval exec exit " +
	"export fc fg getopts hash help history jobs kill let local logout mapfile popd printf pushd read readarray readonly return set shift " +
	"shopt source suspend time times trap type typeset ulimit umask unalias unset wait " +
	// PowerShell's, for its folder, variables, aliases and modules.
	"chdir set-location sl push-location pop-location set-alias sal new-alias nal import-alias ipal set-variable sv new-variable nv " +
	"clear-variable clv remove-variable rv set-item si new-item ni clear-item cli remove-item import-module ipmo remove-module rmo " +
	// What moves or makes a link: arguments are checked for links into `.git` before the first command runs.
	"mv move move-item mi mvi ren rename-item rni ln mklink"
).split(" "));

/** Whether `command` passes without asking: a command of the allowlist, or several joined by `&&`, each allowed by
 *  itself. Every other way to join commands asks.
 *  shortcut: links are looked at before the first command runs, so one that `git checkout` or `tar` brings is not seen;
 *  check again between the commands if those are ever offered by "always allow". */
function isAllowed(command: string, cwd: string): boolean {
	const parts = command.split("&&");
	// `@name`: PowerShell puts there a list the command before may have kept (`-OutVariable name`).
	const changes = (part: string) => /=/.test(words(part)[0]) || CHANGES_NEXT.has(programName(words(part)[0])) || /\s@/.test(part);
	return risks(command).length === 0 && parts.every((p) => allowedAlone(p, cwd)) && (parts.length === 1 || !parts.some(changes));
}

/** Whether a single command passes: it must start with an entry of the allowlist, word by word, and every following
 *  word must be a plain argument. */
function allowedAlone(command: string, cwd: string): boolean {
	if (!simpleAndInside(command, cwd)) return false;
	const have = words(command);
	const entry = allowlist().find((e) => words(e).every((w, i) => have[i] === w));
	// Arguments land nowhere protected either: an entry `cp` must not let `cp x .git/hooks/pre-commit` through.
	const rest = entry === undefined ? [] : have.slice(words(entry).length);
	return entry !== undefined && rest.every((a) => plainArgument(a) && !protectedArgument(cwd, a));
}

/** A program's name as Windows finds it: `Python.EXE` is `python`. */
function programName(word: string): string {
	return word.toLowerCase().replace(/\.(exe|com|cmd|bat|ps1)$/, "");
}

// Programs that run whatever their arguments say: never offered for the allowlist, alone or with a subcommand.
const RUNNERS = new Set(["cmd", "powershell", "pwsh", "bash", "sh", "zsh", "wsl", "python", "python3", "py", "pythonw",
	"node", "deno", "bun", "bunx", "npx", "pnpx", "uv", "uvx", "pipx", "ruby", "perl", "php", "env", "xargs", "start",
	"invoke-expression", "iex", "invoke-item", "ii", "start-process", "saps", "invoke-command", "icm", "sudo", "runas",
	"cscript", "wscript", "mshta", "rundll32", "regsvr32", "msiexec", "forfiles", "schtasks", "at"]);
// Programs that only list, offered alone even with flags (`ls -la` → `ls`).
const LISTERS = new Set(["ls", "dir", "pwd", "get-childitem", "gci", "get-location"]);
// The only "program subcommand" pairs "always allow" offers. Any other first word may be an operand (`cp src`
// would allow `cp src -rT .git/hooks`) or a door to anything (`git config` sets `diff.external`, `npm run` runs
// any script of package.json): those are not offered, the user can still add them to the list by hand.
// Building and testing run the project's own code: offering them is the user's choice of trust in that code.
const SUBCOMMANDS: Record<string, string[]> = {
	// Not `grep`: `git grep -O<program>` runs that program.
	git: ["status", "diff", "log", "show", "blame", "ls-files", "rev-parse", "describe", "shortlog"],
	cargo: ["build", "check", "test", "clippy", "fmt", "doc", "bench", "tree", "metadata"],
	npm: ["test", "ls", "outdated"],
	pnpm: ["test", "ls", "outdated"],
	yarn: ["test"],
	go: ["build", "test", "vet"],
	dotnet: ["build", "test"],
};

/** What "always allow" would add: a known program and subcommand (`cargo build`), a lister alone, or nothing. */
function allowAs(command: string, cwd: string): string | null {
	if (!simpleAndInside(command, cwd)) return null;
	const all = words(command);
	const [program, sub] = all;
	// A path to a program (`./x`, `C:\x\y`) runs whatever is there.
	if (!program || /[\\/:]/.test(program)) return null;
	const name = programName(program);
	if (RUNNERS.has(name) || !all.slice(1).every((a) => plainArgument(a) && !protectedArgument(cwd, a))) return null;
	if (LISTERS.has(name)) return program;
	// Own keys only: `constructor` is not a program with subcommands.
	return sub && Object.hasOwn(SUBCOMMANDS, name) && SUBCOMMANDS[name].includes(sub) ? `${program} ${sub}` : null;
}

type Patcher = (path: string, oldContent: string, newContent: string) => string;
let patcher: Promise<Patcher | null> | undefined;

/** Pi's own diff (the same format as the patch Pi reports after an edit). Inside Pi this import maps to Pi's copy. */
function loadPatcher(): Promise<Patcher | null> {
	patcher ??= import("@earendil-works/pi-coding-agent")
		.then((m: any) => (typeof m.generateUnifiedPatch === "function" ? m.generateUnifiedPatch : null))
		.catch(() => null);
	return patcher;
}

const lf = (text: string) => text.replaceAll("\r\n", "\n");

/** Current content of the target, `""` for a new file. Throws when it must not or cannot be previewed. */
function currentContent(cwd: string, path: string, isEdit = false): string {
	if (onNetwork(cwd, path)) throw new Error("network path, not read before your decision");
	let abs = resolve(cwd, asWritten(path));
	// An edit takes a file that is there under another spelling; a write makes the one it names.
	if (isEdit && !present(abs)) abs = resolve(cwd, normalize(path));
	if (!existsSync(abs)) return "";
	const stat = statSync(abs);
	if (!stat.isFile()) throw new Error("not a regular file");
	if (stat.size > PREVIEW_MAX_BYTES) throw new Error("file too big for a preview");
	return lf(readFileSync(abs, "utf8"));
}

/** What tells whether a file changed: its time and size; empty when there is none (or on the network, never touched). */
function stamp(cwd: string, path: unknown): string {
	if (typeof path !== "string") return "";
	try {
		if (onNetwork(cwd, path)) return "";
		const { mtimeMs, size } = statSync(resolve(cwd, asWritten(path)));
		return `${mtimeMs} ${size}`;
	} catch {
		return "";
	}
}

const lineCount = (text: string) => text.split("\n").length;

/** Diff preview of a write or edit, or `null` for other tools. Never throws: a failed preview must not block the dialog. */
async function preview(toolName: string, input: Record<string, any>, cwd: string): Promise<string | null> {
	if (toolName !== "write" && toolName !== "edit") return null;
	if (typeof input.path !== "string") return null;
	try {
		const patch = await loadPatcher();
		if (!patch) return "(preview unavailable: Pi's diff not found)";
		const before = currentContent(cwd, input.path, toolName === "edit");
		if (toolName === "write") {
			if (typeof input.content !== "string") return null;
			const after = lf(input.content);
			if (after === before) return "(same content as the current file)";
			if (Math.max(lineCount(before), lineCount(after)) > DIFF_MAX_FILE_LINES) {
				return `(preview skipped: large file, ${lineCount(before)} → ${lineCount(after)} lines)`;
			}
			return cut(patch(input.path, before, after));
		}
		// edit: Pi's current argument shape is `edits[]`; the legacy one is a single oldText/newText.
		const edits: { oldText: string; newText: string }[] = Array.isArray(input.edits)
			? input.edits
			: typeof input.oldText === "string"
				? [{ oldText: input.oldText, newText: input.newText ?? "" }]
				: [];
		let after = before;
		const exact = edits.every((e) => {
			const old = lf(String(e.oldText));
			const at = after.indexOf(old);
			if (at < 0 || after.indexOf(old, at + 1) >= 0) return false; // missing or not unique: Pi will search fuzzily
			after = after.slice(0, at) + lf(String(e.newText)) + after.slice(at + old.length);
			return true;
		});
		const small = Math.max(lineCount(before), lineCount(after)) <= DIFF_MAX_FILE_LINES;
		if (exact && small) return cut(patch(input.path, before, after));
		const note = exact
			? "(preview around the changes only: the file is large)"
			: "(approximate preview: text to replace not found as is, Pi will search for it)";
		const parts = edits.map((e) => {
			const [o, n] = [lf(String(e.oldText)), lf(String(e.newText))];
			if (Math.max(lineCount(o), lineCount(n)) > DIFF_MAX_FILE_LINES) return `(one change of ${lineCount(o)} → ${lineCount(n)} lines not previewed)`;
			return patch(input.path, o, n);
		});
		return cut([note, ...parts].join("\n"));
	} catch (e) {
		return `(preview unavailable: ${e instanceof Error ? e.message : e})`;
	}
}

function cut(diff: string): string {
	const lines = diff.split("\n");
	if (lines.length <= PREVIEW_MAX_LINES) return diff;
	const hidden = lines.length - PREVIEW_MAX_LINES;
	return [...lines.slice(0, PREVIEW_MAX_LINES), `… preview cut: ${hidden} lines not shown`].join("\n");
}

/** After approval, nothing may change what runs: later `tool_call` handlers see the input but cannot mutate it. */
function deepFreeze<T>(value: T): T {
	if (value && typeof value === "object" && !Object.isFrozen(value)) {
		Object.freeze(value);
		for (const v of Object.values(value as Record<string, unknown>)) deepFreeze(v);
	}
	return value;
}

/** One of Pier's browser tools that only look, registered by Pi's own MCP support (not an extension's look-alike).
 *  Given a `filename`, it writes what it read over that file of the project: no longer only a look. */
function isBrowserRead(tool: string | null, input: any): boolean {
	return tool !== null && BROWSER_READS.has(tool) && input.filename === undefined;
}

/** The tool of Pier's browser called `name`, registered by Pi's own MCP support; null for any other. */
function browserTool(pi: any, name: string): string | null {
	const m = /^mcp__pier[-_]browser__(.+)$/.exec(name);
	if (!m) return null;
	const tool = (pi.getAllTools?.() ?? []).find((t: any) => t.name === name);
	return tool?.sourceInfo?.source === "builtin" && tool?.sourceInfo?.path === "builtin:mcp" ? m[1] : null;
}

/** The site of an address as the browser takes it, `www.` left out; null when it is not one of the web. */
function siteOf(address: unknown): string | null {
	if (typeof address !== "string") return null;
	try {
		const url = new URL(address.includes("://") ? address.trim() : `http://${address.trim()}`);
		if (!/^https?:$/.test(url.protocol)) return null;
		return url.hostname.replace(/\.$/, "").replace(/^www\./, "") || null;
	} catch {
		return null;
	}
}

/** The sites a gesture in the browser is on, for the user to allow; null when it asks each time.
 *  Pi works in one of the open pages, not said which: all their sites count. */
async function gestureSites(tool: string | null, input: any): Promise<string[] | null> {
	if (tool === null || !BROWSER_GESTURES.has(tool) || input.filename !== undefined) return null;
	const steps = tool === "browser_steps" && Array.isArray(input.steps) ? input.steps : [];
	const goes = tool === "browser_navigate" ? [input.url] : steps.filter((s: any) => s?.do === "open").map((s: any) => s.text ?? s.key ?? s.url ?? s.value); // as pier-browser.cjs reads it
	const sites = goes.map(siteOf);
	if (tool !== "browser_navigate" && steps[0]?.do !== "open") {
		try {
			const pages = await (await fetch(`${process.env.PIER_BROWSER}/json/list`, { signal: AbortSignal.timeout(3000) })).json();
			sites.push(...pages.filter((p: any) => p.type === "page" && p.url !== "about:blank").map((p: any) => siteOf(p.url)));
		} catch {
			return null;
		}
	}
	return sites.length && !sites.includes(null) ? [...new Set(sites as string[])] : null;
}

/** Waits while the user has the page (they clicked in it: Pier says so). Whether it waited. */
async function waitForPage(signal: AbortSignal | undefined): Promise<boolean> {
	let waited = false;
	// Pier answers within a minute: "wait" to be asked again.
	while (process.env.PIER_BROWSER) {
		const said = await fetch(`${process.env.PIER_BROWSER}/pier/turn`, { signal }).then((r) => r.text(), () => "go");
		if (signal?.aborted || said === "go") return waited;
		waited = true;
		if (said !== "wait") return waited;
	}
	return waited;
}
const PAGE_BACK = "Not done: the user took the page for a moment, and gave it back. It may have changed: take a new snapshot, then go on.";

/** Pi's own search for tools the model has not been shown (Pier's browser's): it only finds them, using one still asks. */
function isToolSearch(pi: any, name: string): boolean {
	if (name !== "tool_search") return false;
	const tool = (pi.getAllTools?.() ?? []).find((t: any) => t.name === name);
	return tool?.sourceInfo?.source === "builtin" && tool?.sourceInfo?.path === "builtin:tool-search";
}

/** Pi's own built-in, not an extension tool registered under the same name. */
function isBuiltin(pi: any, name: string): boolean {
	const tool = (pi.getAllTools?.() ?? []).find((t: any) => t.name === name);
	return tool?.sourceInfo?.source === "builtin";
}

// ------------------------------------------------------------------------------------------ signing in to a forge

// The forges Pi may ask Pier to sign in to, and the tool that keeps each one's accounts.
const FORGES: Record<string, { name: string; cli: string; host: string; winget: string }> = {
	github: { name: "GitHub", cli: "gh", host: "github.com", winget: "GitHub.cli" },
	gitlab: { name: "GitLab", cli: "glab", host: "gitlab.com", winget: "GLab.GLab" },
	forgejo: { name: "Forgejo", cli: "tea", host: "codeberg.org", winget: "Gitea.tea" },
};
// How long the tool waits for the user to finish signing in.
const SIGN_IN_WAIT_MS = 15 * 60 * 1000;
// This file, to know the `pier_connect` tool Pi runs is this one (it asks by itself, so the gate lets it pass).
const SELF = (() => {
	try {
		return fileURLToPath(import.meta.url).replace(/\//g, "\\").toLowerCase();
	} catch {
		return null;
	}
})();

function validHost(h: unknown): h is string {
	return typeof h === "string" && h.length > 0 && h.length < 254 && !/^[.-]/.test(h) && /^[A-Za-z0-9.:-]+$/.test(h);
}

/** The forge tool's program: on PATH, or where winget puts it (installed after Pier started). Always by its whole
 *  path: by its name alone, Windows would run one the project holds. Null when it is not installed. */
function forgeProgram(cli: string): string | null {
	const exe = `${cli}.exe`;
	const dirs = [
		...(process.env.PATH ?? "").split(";").map((d) => d.replace(/"/g, "").trim()).filter((d) => isAbsolute(d)),
		join(process.env.LOCALAPPDATA ?? "", "Microsoft", "WinGet", "Links"),
		join(process.env.ProgramFiles ?? "C:\\Program Files", "GitHub CLI"),
		join(process.env.ProgramFiles ?? "C:\\Program Files", "glab"),
		join(process.env["ProgramFiles(x86)"] ?? "C:\\Program Files (x86)", "glab"),
	];
	for (const d of dirs) {
		const p = join(d, exe);
		if (existsSync(p)) return p;
	}
	return null;
}

function runForge(cli: string, args: string[]): Promise<{ ok: boolean; text: string; missing: boolean }> {
	return new Promise((done) => {
		const program = forgeProgram(cli);
		if (program === null) return done({ ok: false, text: "", missing: true });
		execFile(program, args, { windowsHide: true, timeout: 20000, env: { ...process.env, GH_PROMPT_DISABLED: "1", NO_COLOR: "1" } }, (err: any, stdout, stderr) => {
			done({ ok: !err, text: `${stdout ?? ""}\n${stderr ?? ""}`, missing: err?.code === "ENOENT" });
		});
	});
}

/** Who is signed in to `host` with the forge's tool: the user name, "" when no one, null when the tool is missing. */
async function signedIn(forge: string, host: string): Promise<string | null> {
	const f = FORGES[forge];
	if (forge === "forgejo") {
		const r = await runForge(f.cli, ["logins", "list", "--output", "csv"]);
		if (r.missing) return null;
		const rows = r.text.split(/\r?\n/).filter((l) => l.includes(",")).map((l) => l.split(",").map((c) => c.trim().replace(/^"|"$/g, "")));
		const head = (rows.shift() ?? []).map((h) => h.toLowerCase());
		const [url, user] = [head.indexOf("url"), head.indexOf("user")];
		const row = rows.find((c) => (c[url] ?? "").replace(/^https?:\/\//, "").replace(/\/$/, "") === host);
		return row ? (row[user] ?? "") || "?" : "";
	}
	const r = await runForge(f.cli, ["auth", "status", "--hostname", host]);
	if (r.missing) return null;
	const m = /Logged in to \S+ (?:account|as) (\S+)/.exec(r.text);
	return m ? m[1] : "";
}

const text = (t: string) => ({ content: [{ type: "text", text: t }], details: {} });

function registerConnect(pi: any) {
	pi.registerTool({
		name: "pier_connect",
		label: "Connect to a forge",
		description:
			"Ask the user to sign in to GitHub, GitLab or Forgejo (Codeberg, Gitea) in Pier, so git, gh, glab and tea work with their account. " +
			"Use it when a repository is private, a push or clone is refused for lack of credentials, or you need the forge's API (pull requests, issues, CI). " +
			"Pier shows a card; the user signs in in their browser; the tool returns the account once it is there. Never ask the user for a token or a password.",
		promptSnippet: "Sign in to GitHub/GitLab/Forgejo through Pier (never ask for tokens)",
		parameters: {
			type: "object",
			properties: {
				forge: { type: "string", enum: ["github", "gitlab", "forgejo"], description: "Which forge" },
				host: { type: "string", description: "The forge's host when not the public one (github.com, gitlab.com, codeberg.org)" },
				reason: { type: "string", description: "Why, in a few words the user reads on the card (\"clone acme/shop, a private repository\")" },
			},
			required: ["forge", "reason"],
		},
		async execute(_id: string, params: any, signal: AbortSignal | undefined, onUpdate: any, ctx: any) {
			const forge = String(params?.forge ?? "").toLowerCase();
			const f = FORGES[forge];
			if (!f) return text(`Unknown forge "${params?.forge}": use github, gitlab or forgejo.`);
			const host = validHost(params?.host) ? params.host.toLowerCase() : f.host;
			const reason = String(params?.reason ?? "").slice(0, 300);
			const before = await signedIn(forge, host);
			if (before === null) {
				return text(`${f.cli} (${f.name}'s tool) is not installed. Ask the user to install it from Pier's Settings › Accounts, or to allow \`winget install --id ${f.winget} -e\`, then call pier_connect again.`);
			}
			if (before) return text(`Already signed in to ${host} as ${before}. Use git and ${f.cli} as usual.`);
			const message = JSON.stringify({
				pier: ENVELOPE_VERSION,
				tool: "pier_connect",
				path: null,
				detail: `Sign in to ${f.name} (${host})${reason ? ` — ${reason}` : ""}`,
				outside: [],
				outsideGuessed: false,
				diff: null,
				risks: [],
				allowAs: null,
				connect: { forge, host, reason },
			});
			const asked = Date.now();
			const ok = await ctx.ui.confirm(`Connect to ${f.name}?`, message, { timeout: TIMEOUT_MS, signal });
			if (ok !== true && unanswered(asked)) return text(NO_ANSWER);
			if (ok !== true) return text("The user did not allow signing in. Do not ask for a token; go on without the account or ask what they prefer.");
			onUpdate?.(text(`Waiting for the user to sign in to ${f.name}: the code is in Pier's right column.`));
			const started = Date.now();
			while (Date.now() - started < SIGN_IN_WAIT_MS) {
				if (signal?.aborted) return text("Stopped while waiting for the sign-in.");
				await new Promise((r) => setTimeout(r, 2000));
				const user = await signedIn(forge, host);
				if (user) return text(`Signed in to ${host} as ${user}. git over https and ${f.cli} now use this account.`);
			}
			return text(`The user did not finish signing in to ${f.name} within 15 minutes.`);
		},
	});
}

/** A tool this extension registers, not another one of its name. */
function isOwn(pi: any, name: string, wanted: string): boolean {
	if (name !== wanted || SELF === null) return false;
	const tool = (pi.getAllTools?.() ?? []).find((t: any) => t.name === name);
	const path = String(tool?.sourceInfo?.path ?? "").replace(/\//g, "\\").toLowerCase();
	return path === SELF;
}

// ------------------------------------------------------------------------------------------------------- documents

const DOCUMENT = /\.(docx|docm|dotx|xlsx|xlsm|xltx|pptx|pptm|potx|ppsx|pdf)$/i;
// As much of a text as Pi's own `read` gives at once.
const LINES_MAX = 2000;
const LETTERS_MAX = 50_000;

/** Runs `pier document …`: what it says, or why not. */
function pierDocument(args: string[], signal?: AbortSignal): Promise<{ ok: boolean; said: string }> {
	const exe = process.env.PIER_EXE;
	if (!exe) return Promise.resolve({ ok: false, said: "Pier is not there." });
	return new Promise((done) => {
		const options = { signal, timeout: 180_000, maxBuffer: 64 * 1024 * 1024, windowsHide: true, encoding: "utf8" as const };
		execFile(exe, ["document", ...args], options, (e, out, err) => done(e ? { ok: false, said: String(err || e.message).trim() } : { ok: true, said: out }));
	});
}

/** The lines `read` was asked for, and how to get the next ones. */
function pageOf(all: string, offset: unknown, limit: unknown): string {
	const lines = all.replace(/\s+$/, "").split("\n");
	const from = Math.max(0, (Number(offset) || 1) - 1);
	if (from >= lines.length) return `[Only ${lines.length} lines.]`;
	const most = Math.min(LINES_MAX, Number(limit) > 0 ? Number(limit) : LINES_MAX);
	const out: string[] = [];
	let letters = 0;
	for (const line of lines.slice(from, from + most)) {
		letters += line.length + 1;
		if (letters > LETTERS_MAX && out.length) break;
		out.push(line.length > LETTERS_MAX ? `${line.slice(0, LETTERS_MAX)}…` : line);
	}
	const next = from + out.length;
	if (next < lines.length) out.push(`\n[${lines.length - next} more lines. Use offset=${next + 1} to continue.]`);
	return out.join("\n");
}

function registerDocuments(pi: any, made: Map<string, string>) {
	pi.registerTool({
		name: "make_document",
		label: "Make a document",
		description:
			"Make a .docx, .pdf, .pptx or .xlsx from a Markdown file you wrote (.csv too for .xlsx). To change it, edit that file and make it again. " +
			"pptx: `## Title` starts a slide, `###` a column. xlsx: `## Sheet`, then a ```csv block; =FORMULAS work. " +
			"Pictures: ![caption](file.png). Optional front matter: title, author, accent (#hex), font, landscape.",
		parameters: {
			type: "object",
			properties: { from: { type: "string" }, path: { type: "string", description: "The document to make" } },
			required: ["from", "path"],
		},
		// Not beside a command of the same message, which may still be writing what goes in.
		executionMode: "sequential",
		async execute(_id: string, params: any, signal: AbortSignal | undefined, _onUpdate: any, ctx: any) {
			const source = String(params?.from ?? "");
			const from = readings(source).map((p) => resolve(ctx.cwd, p)).find((p) => existsSync(p)) ?? resolve(ctx.cwd, asWritten(source));
			const to = resolve(ctx.cwd, asWritten(String(params?.path ?? "")));
			// As the approval saw it: `folder./x.docx`, which Windows would open as `folder/x.docx`, is not there.
			const { ok, said } = await pierDocument(["make", from, toNamespacedPath(to)], signal);
			if (!ok) throw new Error(said);
			made.set(to.toLowerCase(), stamp(ctx.cwd, to));
			return text(said);
		},
	});
	const known = new Map<string, string>();
	// `read` gives a document's bytes as if they were text: its words are put in their place.
	pi.on("tool_result", async (event: any, ctx: any) => {
		const path = event.input?.path;
		if (event.toolName !== "read" || !isBuiltin(pi, "read") || typeof path !== "string" || !DOCUMENT.test(path.trim())) return undefined;
		// Read already, so allowed. Pi finds a name written with a plain apostrophe or space for another.
		const names = readings(path).flatMap((p) => [p, p.replace(/'/g, "\u2019")]).map((p) => resolve(ctx.cwd, p));
		const file = names.find((p) => existsSync(p));
		if (!file) return event.isError ? undefined : { ...text("This document could not be read: Pier does not find it."), isError: true };
		const { mtimeMs, size } = statSync(file);
		const key = `${file} ${mtimeMs} ${size}`;
		let all = known.get(key);
		if (all === undefined) {
			const { ok, said } = await pierDocument(["read", file], ctx.signal);
			if (!ok) return { ...text(`This document could not be read: ${said}`), isError: true };
			all = said;
			known.clear(); // one at a time: read page after page
			known.set(key, all);
		}
		return { ...text(all.trim() ? pageOf(all, event.input.offset, event.input.limit) : "[No text in this document.]"), isError: false };
	});
}

// ---- What the user lets Pi spend: past it, Pi asks before its next request to the model ----

/** Pier's settings, where the limits are, and beside it what each day cost. Not set: no Pier, no limit. */
const SETTINGS = process.env.PIER_SETTINGS;
const SPENT = SETTINGS ? join(dirname(SETTINGS), "spent") : undefined;
/** From this share of a limit, the user is told once. */
const NEAR = 0.8;

/** The limits in dollars, read at each request so that a change holds at once; 0 for none. */
function limits(): { conversation: number; day: number } {
	try {
		const s = JSON.parse(readFileSync(SETTINGS!, "utf8").replace(/^\uFEFF/, ""));
		return { conversation: Number(s.conversationLimit) || 0, day: Number(s.dayLimit) || 0 };
	} catch {
		return { conversation: 0, day: 0 };
	}
}

/** Today's file: a line for each thing paid, in dollars, or "to 12.5" where the user let Pi go on up to that. */
function writeDay(line: string) {
	if (!SPENT) return;
	try {
		const today = new Date().toLocaleDateString("sv-SE");
		mkdirSync(SPENT, { recursive: true });
		for (const old of readdirSync(SPENT)) if (/^\d{4}-\d\d-\d\d$/.test(old) && old < today) rmSync(join(SPENT, old), { force: true });
		appendFileSync(join(SPENT, today), `${line}\n`);
	} catch {
		// A full disk must not stop Pi: the day counts a little less.
	}
}

function readDay(): { spent: number; upTo: number } {
	const day = { spent: 0, upTo: 0 };
	try {
		for (const line of readFileSync(join(SPENT!, new Date().toLocaleDateString("sv-SE")), "utf8").split("\n")) {
			if (line.startsWith("to ")) day.upTo = Math.max(day.upTo, Number(line.slice(3)) || 0);
			else day.spent += Number(line) || 0;
		}
	} catch {
		// nothing paid today
	}
	return day;
}

/** What Pi counts for the whole session, as its own statistics do. */
function sessionCost(ctx: any): number {
	let sum = 0;
	for (const e of ctx.sessionManager.getEntries()) sum += (e.type === "message" ? e.message : e).usage?.cost?.total ?? 0;
	return sum;
}

// What Pi reaches for the most. Those of the second list are named only when they are there.
const USUAL = ["python", "node", "npm", "git", "cargo", "dotnet", "java", "go", "gcc", "make", "cmake", "docker", "php", "ruby", "ffmpeg", "jq"];
const OTHERS =
	"py uv pip pnpm yarn bun deno rustup javac mvn gradle kotlin g++ clang cl ninja nuget composer perl Rscript julia lua zig swift flutter dart gh glab kubectl helm terraform az aws gcloud psql mysql sqlite3 redis-cli mongosh magick pandoc typst pdflatex tesseract yt-dlp 7z curl winget code adb".split(" ");

/** The programs found in `path`, in one line for the model: it does not lose a turn, and tokens, trying one that is not there. */
export async function programs(path: string): Promise<string> {
	const dirs = [...new Set(path.split(";").map((d) => d.trim().replace(/^"|"$/g, "")).filter(Boolean))];
	const files = await Promise.all(dirs.map((dir) => readdir(dir).catch(() => [] as string[])));
	// By name, the first folder that has it: the one that runs.
	const first = new Map<string, string>();
	files.forEach((names, i) => {
		for (const file of names) {
			const name = file.toLowerCase().replace(/\.(exe|cmd|bat)$/, "");
			if (!first.has(name)) first.set(name, join(dirs[i], file));
		}
	});
	// Windows puts a `python` and a `python3` there that only open the Store.
	const real = async (name: string) => {
		const file = first.get(name.toLowerCase());
		return !!file && !/PythonRedirector/i.test(await readlink(file).catch(() => ""));
	};
	const here = new Set<string>();
	await Promise.all([...USUAL, ...OTHERS, "python3"].map(async (name) => (await real(name)) && here.add(name)));
	const python = here.has("python") || here.has("python3") || here.has("py");
	const say = (name: string) => (name === "python" && !here.has("python3") ? "python (not python3)" : name);
	const found = [...USUAL, ...(here.has("python") ? [] : ["python3"]), ...OTHERS].filter((name) => here.has(name)).map(say);
	const missing = USUAL.filter((name) => !here.has(name) && !(name === "python" && python));
	return [
		`Programs on this PC: ${found.join(", ") || "none of the usual ones"}.`,
		missing.length ? `Not found: ${missing.join(", ")}.` : "",
		"If the task needs one that is missing, say which and why; install nothing unless the user asks.",
	]
		.filter(Boolean)
		.join(" ");
}

function registerPrograms(pi: any) {
	if (process.platform !== "win32") return;
	// Looked for once: the same words at each request, so what the provider keeps of them stays good. Waited for 2 s, once: a
	// folder of PATH may be on a drive that does not answer. Later than that, it goes with the next message.
	let said = "";
	const looked = programs(process.env.PATH ?? "").then((line) => void (said = line), () => {});
	let waited = false;
	pi.on("before_agent_start", async (event: any) => {
		if (!said && !waited) await Promise.race([looked, new Promise<void>((done) => setTimeout(done, 2000).unref())]);
		waited = true;
		if (said && event.systemPromptOptions?.sections) event.systemPromptOptions.sections["pier-programs"] = said;
	});
}

const dollars = (n: number) => `$${n.toFixed(2)}`;

function registerLimits(pi: any) {
	// An agent's Pi: the conversation that called it counts for all, and asks once for all (pier-agents.ts).
	if (process.env.PIER_AGENT) {
		pi.on("context", async (_event: any, ctx: any) => {
			if ((await ctx.ui.confirm("pier-spend", "", { signal: ctx.signal })) !== true) ctx.abort();
		});
		return;
	}
	// What the agents at work have cost: the session has it only once their call is over.
	const agents = new Map<object, number>();
	// Of the session's cost, what is in the day's file: what an older conversation cost before is not today's.
	let counted = 0;
	let upTo = 0;
	const told = new Set<string>();
	const count = (ctx: any) => {
		const now = sessionCost(ctx);
		if (now > counted) writeDay(String(now - counted));
		counted = now;
	};

	const ask = async (ctx: any): Promise<boolean> => {
		count(ctx);
		const max = limits();
		const atWork = [...agents.values()].reduce((a, b) => a + b, 0);
		const day = max.day ? readDay() : { spent: 0, upTo: 0 };
		const all = [
			{ limit: max.conversation, spent: counted + atWork, upTo, what: "This conversation has cost", more: (n: number) => (upTo = n) },
			{ limit: max.day, spent: day.spent + atWork, upTo: day.upTo, what: "All your conversations today have cost", more: (n: number) => writeDay(`to ${n}`) },
		];
		for (const { limit, spent, upTo, what, more } of all) {
			if (!limit) continue;
			const end = Math.max(limit, upTo);
			if (spent >= end) {
				const go = `Go on, up to ${dollars(spent + limit)}`;
				const answer = await ctx.ui.select(`${what} ${dollars(spent)}. Your limit is ${dollars(limit)}.`, [go, "Stop here"], { signal: ctx.signal });
				if (answer !== go) {
					ctx.abort();
					return false;
				}
				more(spent + limit);
			} else if (spent >= end * NEAR && !told.has(what + end)) {
				told.add(what + end);
				ctx.ui.notify(`${what} ${dollars(spent)}. Pi will ask before it goes past ${dollars(end)}.`);
			}
		}
		return true;
	};
	// One question at a time: several agents may come to the limit together.
	let asking: Promise<boolean> | undefined;
	const mayGoOn = (ctx: any) => (asking ??= ask(ctx).finally(() => (asking = undefined)));
	Object.defineProperty(globalThis, Symbol.for("pier.spend"), { value: { agents, mayGoOn }, configurable: true });

	pi.on("session_start", async (_event: any, ctx: any) => {
		counted = sessionCost(ctx);
	});
	pi.on("context", async (_event: any, ctx: any) => {
		await mayGoOn(ctx);
	});
	pi.on("turn_end", async (_event: any, ctx: any) => {
		agents.clear();
		count(ctx);
	});
	pi.on("session_compact", async (_event: any, ctx: any) => count(ctx));
	pi.on("session_shutdown", async (_event: any, ctx: any) => count(ctx));
}

// ---- The packages a command installs: whether they exist, since when, and how many people use them ----

type Site = "npm" | "PyPI" | "crates.io";
// What installs or runs packages, once the options are taken out: all the names that follow, or the first one.
const INSTALLS: [RegExp, Site, "all" | "first" | "create"][] = [
	[/^(?:(?:npm|pnpm|bun) (?:install|i|in|add)|yarn (?:global |workspace \S+ )?add) /, "npm", "all"],
	[/^(?:npx|pnpx|bunx|npm (?:exec|x)|(?:pnpm|yarn) dlx|bun x) /, "npm", "first"],
	[/^(?:npm (?:create|init)|(?:pnpm|yarn|bun) create) /, "npm", "create"],
	[/^(?:pip[\d.]* install|uv (?:pip install|add|tool install)|pipx install|poetry add|pdm add) /, "PyPI", "all"],
	[/^(?:uvx|uv tool run|pipx run) /, "PyPI", "first"],
	[/^cargo (?:add|install|binstall) /, "crates.io", "all"],
];
// Options followed by a value that is not a package.
const WITH_VALUE = new Set(("-w --workspace -C --prefix --tag --registry --filter -F -r --requirement -c --constraint -e --editable -t --target --root -i --index-url " +
	"--extra-index-url -f --find-links --platform --python-version --python -p --package --from --with --features --version --vers --rename --manifest-path --bin " +
	"--example --branch --rev --git --path --target-dir --profile -j --jobs --index --config --group --extra --loglevel --cache").split(" "));
const ELSEWHERE = /^(?:--(?:registry|index-url|extra-index-url|index|find-links|git|path)(?:=|$)|-i$|-f$)/;
const SHELL_PROGRAMS = new Set(["bash", "sh", "zsh", "pwsh", "powershell", "cmd", "wsl"]);
const PACKAGES_MAX = 10;
const PACKAGE_WAIT_MS = 4000;
const DAY_MS = 24 * 3600 * 1000;
/** Younger than this, a package had no time to be looked at by others. */
const NEW_DAYS = 30;

/** The packages `command` would fetch by name. shortcut: read from its text, as the risks are; those a file lists
 *  (package.json, requirements.txt) are not seen, read these files if Pi often goes that way. */
export function packagesOf(command: string, cwd: string): { name: string; site: Site; elsewhere: boolean }[] {
	const found = new Map<string, { name: string; site: Site; elsewhere: boolean }>();
	const plain = command
		.replace(/[\\`]\r?\n/g, " ")
		.replace(/<<-?\s*(['"]?)(\w+)\1[^]*?\n\s*\2\b/g, "") // a text written to a file, not run
		.replace(/(^|\s)#.*$/gm, "$1")
		.replace(/(\s)\d?>>?(?!=)\s*(?:&\d|[^\s;|&]+)/g, "$1");
	const parts: string[][] = [[]];
	for (const [w] of plain.matchAll(/"[^"]*"|'[^']*'|&&|\|\||[;|&()\n]|[^\s;|&()"']+/g)) /^[;|&()\n]/.test(w) ? parts.push([]) : parts.at(-1)!.push(w);
	for (const part of parts) {
		const all = part.map((w) => w.replace(/^(["'])(.*)\1$/s, "$2"));
		const name = (w = "") => programName(w.split(/[\\/]/).at(-1)!);
		while (all.length && (/^(?:\w+=|-|\/c$)/i.test(all[0]) || SHELL_PROGRAMS.has(name(all[0])) || ["sudo", "env", "time", "corepack"].includes(name(all[0])))) {
			// `bash -c "npm install x"`: the words between the quotes are the command.
			if (/\s/.test(all[0]) && !/^\w+=/.test(all[0])) break;
			all.shift();
		}
		if (/\s/.test(all[0] ?? "") && SHELL_PROGRAMS.has(name(part[0]))) {
			for (const p of packagesOf(all[0], cwd)) found.set(p.site + p.name, p);
			continue;
		}
		if (/^(?:python[\d.]*|py)$/.test(name(all[0])) && all.includes("-m")) all.splice(0, all.indexOf("-m") + 1);
		if (!all.length) continue;
		const bare = [name(all[0])];
		const named: string[] = []; // `npx -p typescript tsc`, `uvx --from black blackd`
		for (let i = 1; i < all.length; i++) {
			const w = all[i];
			const [, from] = /^(?:-p|--package|--from)(?:=(.+))?$/.exec(w) ?? [undefined, undefined];
			if (/^(?:-p|--package|--from)(?:=|$)/.test(w)) named.push(from ?? all[i + 1] ?? "");
			if (WITH_VALUE.has(w)) i++;
			else if (!/^[-+]./.test(w)) bare.push(w);
		}
		const text = `${bare.join(" ")} `;
		for (const [re, site, which] of INSTALLS) {
			const head = re.exec(text)?.[0];
			if (head === undefined) continue;
			const rest = bare.slice(head.trim().split(" ").length);
			const specs = which === "all" ? rest : which === "first" && named.length ? named : rest.slice(0, 1);
			for (const spec of specs) {
				let pkg = packageName(spec, site);
				if (pkg && which === "create") pkg = pkg.startsWith("@") ? null : `create-${pkg}`;
				// Already in the project: `npx tsc` runs that one.
				if (!pkg || (which === "first" && site === "npm" && existsSync(join(cwd, "node_modules/.bin", pkg)))) continue;
				found.set(site + pkg, { name: pkg, site, elsewhere: all.some((w) => ELSEWHERE.test(w)) || hasOwnRegistry(pkg, site, cwd) });
			}
		}
	}
	return [...found.values()];
}

/** The name in `react@18`, `requests[socks]>=2`, `x@npm:real`; null for a path, an address or a variable. */
function packageName(spec: string, site: Site): string | null {
	if (site === "PyPI") return /^([A-Za-z0-9][\w.-]*)(?:\[[\w,.-]*\])?(?:$|[=<>!~;@\s])/.exec(spec)?.[1].replace(/^.*\.(?:whl|gz|zip)$/, "") || null;
	const [, name, version = ""] = /^(@?[^@]+)(?:@(.*))?$/s.exec(spec) ?? [];
	if (site === "npm" && version.startsWith("npm:")) return packageName(version.slice(4), site);
	if (!name || /[:\/]/.test(version)) return null;
	return (site === "npm" ? /^(?:@[\w.~-]+\/)?[A-Za-z0-9_~][\w.~-]*$/ : /^[A-Za-z][\w-]*$/).test(name) && !/\.tgz$/.test(name) ? name : null;
}

/** Whether the user gets such packages from a place of their own: the public site must not be told their names. */
function hasOwnRegistry(name: string, site: Site, cwd: string): boolean {
	const env = (site === "npm" ? ["npm_config_registry"] : site === "PyPI" ? ["PIP_INDEX_URL", "PIP_EXTRA_INDEX_URL", "UV_INDEX_URL", "UV_DEFAULT_INDEX", "UV_INDEX"] : [])
		.map((k) => process.env[k] ?? "").filter(Boolean);
	const files = site === "npm" ? [join(cwd, ".npmrc"), join(homedir(), ".npmrc")] : site === "PyPI" ? [join(process.env.APPDATA ?? "", "pip", "pip.ini")] : [];
	const scope = /^@[^/]+/.exec(name)?.[0];
	for (const file of files) {
		try {
			for (const line of readFileSync(file, "utf8").split(/\r?\n/)) {
				const [, key, value] = /^\s*([^=\s]+)\s*=\s*(.+)$/.exec(line) ?? [];
				if (value && (site === "npm" ? key === "registry" || (scope && key === `${scope}:registry`) : /index-url$/.test(key))) env.push(value);
			}
		} catch {
			// no such file
		}
	}
	return env.some((url) => !/^["']?https:\/\/(?:registry\.npmjs\.org|registry\.yarnpkg\.com|pypi\.org)(?:\/|["']?\s*$)/.test(url));
}

/** The answer of a registry; null: it has no such package. */
async function asked(url: string, signal: AbortSignal): Promise<any> {
	const r = await fetch(url, { signal, headers: { "user-agent": "Pier", accept: "application/json" } });
	if (r.status === 404) return null;
	if (!r.ok) throw new Error(`${r.status}`);
	return r.json();
}

const short = (n: number) => new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 }).format(n);
function since(date: number): string {
	const days = Math.floor((Date.now() - date) / DAY_MS);
	return days < 1 ? "first published today" : days < 60 ? `first published ${days} day${days > 1 ? "s" : ""} ago` : `first published in ${new Date(date).getFullYear()}`;
}

/** What is known of a package, in a few words, and whether it is worth a warning. */
async function lookAt(name: string, site: Site, signal: AbortSignal): Promise<{ says: string; risky: boolean }> {
	const missing = { says: `${name} is not on ${site}`, risky: true };
	let week: number | undefined;
	let few = 0;
	let first: number;
	if (site === "npm") {
		week = (await asked(`https://api.npmjs.org/downloads/point/last-week/${name}`, signal))?.downloads ?? 0;
		// Its date is in a file of megabytes when it is well known: not asked for then.
		if (week! >= 50_000) return { says: `${name}: ${short(week!)} downloads a week`, risky: false };
		const all = await asked(`https://registry.npmjs.org/${name.replace("/", "%2F")}`, signal);
		if (!all) return missing;
		if (/-security/.test(all["dist-tags"]?.latest ?? "")) return { says: `${name}: taken down by npm`, risky: true };
		first = Date.parse(all.time?.created);
		few = 500;
	} else if (site === "PyPI") {
		const all = await asked(`https://pypi.org/pypi/${name}/json`, signal);
		if (!all) return missing;
		first = Math.min(...Object.values<any[]>(all.releases ?? {}).flat().map((f) => Date.parse(f.upload_time_iso_8601)));
		if (!Number.isFinite(first)) return { says: `${name}: nothing published on PyPI`, risky: true };
	} else {
		const all = await asked(`https://crates.io/api/v1/crates/${name}?include=downloads`, signal);
		if (!all) return missing;
		first = Date.parse(all.crate.created_at);
		week = typeof all.crate.recent_downloads === "number" ? Math.round(all.crate.recent_downloads / 13) : undefined; // counted over 90 days
		few = 100;
	}
	const says = [week === undefined ? "" : `${short(week)} downloads a week`, Number.isFinite(first) ? since(first) : ""].filter(Boolean).join(", ");
	return { says: `${name}: ${says}`, risky: (week ?? few) < few || Date.now() - first < NEW_DAYS * DAY_MS };
}

/** What the card says of the packages of `command`: warnings, and the rest. Never holds the request more than a few seconds. */
async function lookAtPackages(command: string, cwd: string, stop?: AbortSignal): Promise<{ risks: string[]; packages: string[] }> {
	const all = packagesOf(command, cwd);
	const signal = AbortSignal.any([AbortSignal.timeout(PACKAGE_WAIT_MS), ...(stop ? [stop] : [])]);
	const seen = await Promise.all(all.slice(0, PACKAGES_MAX).map(async ({ name, site, elsewhere }) => {
		if (elsewhere) return { says: `${name}: not checked, it does not come from ${site}`, risky: false };
		return lookAt(name, site, signal).catch(() => ({ says: `${name}: not checked, ${site} did not answer`, risky: false }));
	}));
	const packages = seen.filter((s) => !s.risky).map((s) => s.says);
	if (all.length > PACKAGES_MAX) packages.push(`${all.length - PACKAGES_MAX} more not checked`);
	return { risks: seen.filter((s) => s.risky).map((s) => s.says), packages };
}

// ---- Keys and passwords, blanked in what a tool gives back before the model gets it ----

/** Stands for a value the model does not see. The tools and programs that run here still use the real one. */
const HIDDEN = "[hidden by Pier]";
// Keys known by their first letters, and signed tokens (JWT).
const KNOWN_KEYS =
	/\b(?:sk-(?:ant|proj|or|svcacct|admin)-[\w-]{16,}|c?sk-[A-Za-z0-9]{20,}|(?:[sr]k_(?:live|test)|whsec)_[A-Za-z0-9]{16,}|gh[pousr]_[A-Za-z0-9]{30,}|github_pat_\w{30,}|glpat-[\w-]{20,}|(?:AKIA|ASIA)[0-9A-Z]{16}\b|AIza[\w-]{35}|xox[abeoprs]-[\w-]{10,}|npm_[A-Za-z0-9]{36}|pypi-[\w-]{50,}|hf_[A-Za-z0-9]{30,}|gsk_[A-Za-z0-9]{40,}|xai-[A-Za-z0-9]{40,}|SG\.[\w-]{16,}\.[\w-]{16,}|eyJ[\w-]{10,}\.eyJ[\w-]{10,}\.[\w-]{10,})/g;
const PRIVATE_KEY = /(-----BEGIN [A-Z ]{0,30}PRIVATE KEY(?: BLOCK)?-----(?:\\r|\\n|\s)+)(?:[\w-]+: [^\n]*\n+)*[A-Za-z0-9+/=]{16,}(?:(?:\\r|\\n|\s)+[A-Za-z0-9+/=]+)*/g;
const VALUE = String.raw`("(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'|[^\s"'\`,;]+)`;
// `API_KEY=…` as in a .env file, `$env:API_KEY = "…"`, and the table PowerShell makes of `Get-ChildItem env:`.
const IN_CAPITALS = new RegExp(
	String.raw`(?<![\w-])((?:[A-Z0-9_]{0,60}_)?(?:[A-Z]{0,20}KEY|TOKEN|SECRET|PASSWORD|PASSWD|PASSPHRASE|PASS|PWD|CREDENTIALS?|SALT)(?:_BASE|_VALUE|_?\d{1,3})?)(=|[ \t]+=[ \t]*|[ \t]{2,}(?==|\S))${VALUE}`, "g");
// `"password": "…"`, `client_secret=…`, `apiKey: '…'`.
const BY_NAME = new RegExp(
	String.raw`(?<![\w-])([\w-]{0,60}?(?:(?:api|access|secret|private|signing|encryption|master|auth|account)[_-]?key|secret|token|password|passwd|passphrase|pwd))(["']?[ \t]*(?:=>|:=|[=:])[ \t]*)${VALUE}`, "gi");
// A file made to hold secrets: there, any value with such a name is one.
const SECRET_FILE = /(?:^|[\s\\/"'=:])(?:\.env(?![\w])[\w.-]*|\.npmrc|\.pypirc|\.netrc|\.pgpass|credentials(?:\.\w+)?|secrets?\.\w+|auth\.json)(?=$|[\s\\/"';|)])/i;

const mixed = (v: string) => /\d/.test(v) && /[A-Za-z]/.test(v);
const random = (v: string) => (v.length >= 16 && /\d/.test(v) && /[a-z]/.test(v) && /[A-Z]/.test(v)) || /^[0-9a-f-]{24,}$/i.test(v);
/** Written there, not a name, a call, a path, an address or an example. */
const literal = (v: string) =>
	v.length >= 4 && !/^(?:[$%<{(@]|https?:|\[hidden|(?:true|false|null|none|undefined|\d{1,5})$|process\.|os\.|import\.|env\.)|[(]|\$\{|[\\/][\w. -]*\.\w{1,6}$|^your[_-]|change_?me|placeholder|^x+$|^\*+$/i.test(v);

/** `text` without the secrets it shows; `strict` for the text of a file made to hold them.
 *  shortcut: the usual forms only; a secret with a plain name, or one a command encodes, goes through. */
export function hideSecrets(text: string, strict = false): string {
	const hide = (isSecret: (v: string, between: string, name: string) => boolean) => (all: string, name: string, between: string, value: string) => {
		const quote = /^["']/.test(value) ? value[0] : "";
		const inside = quote ? value.slice(1, -1) : value;
		return literal(inside) && isSecret(inside, between, name) ? `${name}${between}${quote}${HIDDEN}${quote}` : all;
	};
	return text
		.replace(PRIVATE_KEY, `$1${HIDDEN}\n`)
		.replace(KNOWN_KEYS, HIDDEN)
		.replace(/(:\/\/[^\s:@\/"'<>]{0,200}:)(?![$<{%])[^\s@\/"'<>]{3,500}@/g, `$1${HIDDEN}@`)
		.replace(/\b(Bearer|bearer|Basic) (?=[A-Za-z._~+\/=-]*\d)[\w.~+\/=-]{16,}/g, `$1 ${HIDDEN}`)
		.replace(/(;(?:password|pwd)=)(?![$<{%[])[^;"'\s]{3,}/gi, `$1${HIDDEN}`)
		// In a table or code (spaces around), a name in capitals may be anything: only what looks like a secret.
		.replace(IN_CAPITALS, hide((v, between, name) => name !== "PWD" && name !== "OLDPWD" && (between === "=" || strict || mixed(v))))
		.replace(BY_NAME, hide((v, between) => strict || (/^[ \t]+=/.test(between) ? random(v) || (v.length >= 8 && mixed(v) && !/^\w+$/.test(v)) : v.length >= 8 && mixed(v) && !/\s/.test(v))));
}

/** Pier's own setting, read each time so that a change holds at once; hidden when it cannot be read. */
function hidesSecrets(): boolean {
	try {
		return JSON.parse(readFileSync(SETTINGS!, "utf8").replace(/^\uFEFF/, "")).hideSecrets !== false;
	} catch {
		return true;
	}
}

/** The result of a tool without its secrets; undefined when it shows none. */
function withoutSecrets(event: any): any[] | undefined {
	if (!Array.isArray(event.content) || !hidesSecrets()) return undefined;
	const strict = Object.values(event.input ?? {}).some((v) => typeof v === "string" && SECRET_FILE.test(v));
	let found = false;
	const content = event.content.map((part: any) => {
		if (part?.type !== "text" || typeof part.text !== "string") return part;
		const text = hideSecrets(part.text, strict);
		found ||= text !== part.text;
		return text === part.text ? part : { ...part, text };
	});
	return found ? content : undefined;
}

/** Whether a tool would write the mark where the user's real value is. */
const writesHidden = (tool: string, input: any) =>
	(tool === "write" || tool === "edit" || SHELLS.has(tool)) && JSON.stringify(input).includes(HIDDEN);

/** Whether a "no" to a request made at `asked` came from the timeout, not from the user. */
function unanswered(asked: number): boolean {
	return TIMEOUT_MS !== undefined && Date.now() - asked >= TIMEOUT_MS - EXPIRY_MARGIN_MS;
}

function tellPier(ctx: any, decision: "allowed" | "denied", tool: string, what: string, by: string) {
	ctx.ui.notify(JSON.stringify({ pier: ENVELOPE_VERSION, auto: decision, tool, detail: what, mode: by }));
}

export default function (pi: any) {
	registerConnect(pi);
	registerPrograms(pi);
	registerLimits(pi);
	// The documents made in this session, as they were then: making one again is asked no more than editing a file, unless
	// the user changed it since.
	const made = new Map<string, string>();
	registerDocuments(pi, made);

	// Each session (a new one, a fork) starts supervised: a mode never outlives the session it was set in.
	let mode = "supervised";
	// Pi's `write` reports no diff, as its `edit` does: the one it is about to make, by call, for its result.
	const written = new Map<string, string>();
	const keepWritten = (event: any, diff: string | null) => {
		if (event.toolName !== "write" || !isBuiltin(pi, "write") || diff === null || diff.length > WRITTEN_MAX) return;
		if (/^@@/m.test(diff)) written.set(event.toolCallId, diff);
	};
	// Read by Pier's agents (pier-agents.ts, in this same Pi): each agent works in the conversation's mode.
	Object.defineProperty(globalThis, Symbol.for("pier.mode"), { get: () => mode, configurable: true });

	pi.on("session_start", async (_event: any, ctx: any) => {
		mode = "supervised";
		ctx.ui.setStatus("pier-supervision", MODES[mode]);
	});

	pi.on("session_shutdown", async (_event: any, ctx: any) => {
		ctx.ui.setStatus("pier-supervision", undefined);
	});

	// Only a prompt can run a command: the model cannot change the mode.
	pi.registerCommand("pier-mode", {
		description: "Pier: permission mode (set from Pier's mode menu)",
		handler: async (args: string, ctx: any) => {
			const wanted = String(args ?? "").trim();
			if (!(wanted in MODES)) {
				ctx.ui.notify(`Unknown mode "${wanted}"; the mode stays ${MODES[mode]}.`);
				return;
			}
			mode = wanted;
			ctx.ui.setStatus("pier-supervision", MODES[mode]);
			// The agents at work follow it too (pier-agents adds one listener for each).
			for (const tell of (globalThis as any)[Symbol.for("pier.mode.listeners")] ?? []) tell(mode);
		},
	});

	pi.on("tool_call", async (event: any, ctx: any) => {
		try {
			const input = event.input ?? {};
			// A read of a network path asks: just touching `\\host\x` can send the user's credentials to that host.
			const networkRead = typeof input.path === "string" && readings(input.path).some(isNetworkPath);
			if (READ_ONLY.has(event.toolName) && isBuiltin(pi, event.toolName) && !networkRead) return undefined;
			if (isToolSearch(pi, event.toolName)) return undefined;
			// Asking to sign in asks the user by itself (even in plan mode: it changes nothing in the folder).
			if (isOwn(pi, event.toolName, "pier_connect")) return undefined;
			if (writesHidden(event.toolName, input)) {
				return { block: true, reason: `Not done: "${HIDDEN}" stands for a real value of the user's that you do not see, and this would write over it. Edit the other lines only, without it in the old or the new text.` };
			}
			const what = detail(event.toolName, input, true);
			const browser = browserTool(pi, event.toolName);
			const waited = browser !== null && (await waitForPage(ctx.signal));
			// Looking at the page in Pier's browser: shown as allowed, never asked, in every mode.
			if (isBrowserRead(browser, input)) {
				tellPier(ctx, "allowed", event.toolName, what, "read-only");
				return undefined;
			}
			if (mode === "plan") {
				tellPier(ctx, "denied", event.toolName, what, MODES[mode]);
				return { block: true, reason: "Plan mode in Pier: read-only. Do not change anything; describe the change instead." };
			}
			if (waited) return { block: true, reason: PAGE_BACK };
			const isFileEdit = (event.toolName === "write" || event.toolName === "edit") && isBuiltin(pi, event.toolName);
			// Not in .git, .pi and the like: a write there would make a later allowed command (git status) run code.
			const plainEdit = isFileEdit && outsideTargets(event.toolName, input, ctx.cwd)?.length === 0 && !isProtected(ctx.cwd, input.path) &&
				// An edit of a file that is not there tries other spellings (another space, another apostrophe): asked, not guessed.
				(event.toolName === "write" || /^[\w.\/\\:@+()-]+$/.test(input.path) || present(resolve(ctx.cwd, asWritten(input.path))));
			// A document is a file like another, unless it takes the place of one that was not made here.
			const isMake = isOwn(pi, event.toolName, "make_document") && typeof input.path === "string";
			const there = isMake ? stamp(ctx.cwd, input.path) : "";
			const plainMake =
				isMake && outsideTargets(event.toolName, input, ctx.cwd)?.length === 0 && !isProtected(ctx.cwd, input.path) &&
				(!there || made.get(resolve(ctx.cwd, asWritten(input.path)).toLowerCase()) === there);
			if (mode === "accept-edits" && (plainEdit || plainMake)) {
				tellPier(ctx, "allowed", event.toolName, what, MODES[mode]);
				deepFreeze(input);
				if (event.toolName === "write") keepWritten(event, await preview("write", input, ctx.cwd));
				return undefined;
			}
			const shellCommand = SHELLS.has(event.toolName) && typeof input.command === "string" ? input.command : null;
			// Only Pi's own shell tools run what the allowlist read: a replaced one may do anything with the text.
			const ownShell = shellCommand !== null && isBuiltin(pi, event.toolName);
			const about = shellCommand === null ? { risks: [], packages: [] } : await lookAtPackages(shellCommand, ctx.cwd, ctx.signal);
			if (ownShell && !about.risks.length && isAllowed(shellCommand, ctx.cwd)) {
				tellPier(ctx, "allowed", event.toolName, what, "allowed command");
				deepFreeze(input);
				return undefined;
			}
			const asIs = stamp(ctx.cwd, input.path);
			const diff = await preview(event.toolName, input, ctx.cwd);
			// Structured, so no text in a command (a marker, a fake warning line) can pass for something else.
			const message = JSON.stringify({
				pier: ENVELOPE_VERSION,
				tool: event.toolName,
				path: typeof input.path === "string" ? input.path : null,
				detail: detail(event.toolName, input, diff !== null && /^@@/m.test(diff)),
				// null: this tool's targets cannot be checked (MCP and extension tools).
				outside: outsideTargets(event.toolName, input, ctx.cwd),
				outsideGuessed: SHELLS.has(event.toolName),
				diff,
				risks: shellCommand !== null ? [...risks(shellCommand), ...about.risks] : isMake && there ? ["replaces the file that is there"] : isMake && onNetwork(ctx.cwd, input.path) ? ["on the network: may replace a file"] : [],
				// What is known of the packages it installs, when nothing is wrong with them.
				packages: about.packages,
				// What Pier's "always allow" button would add; null when this command can never be allowlisted.
				allowAs: ownShell ? allowAs(shellCommand, ctx.cwd) : null,
				// The sites a gesture in the browser is on: Pier answers by itself where the user allowed them all.
				sites: (await gestureSites(browser, input)) ?? [],
			});
			const asked = Date.now();
			// With Pi's own signal: Stop would wait for the answer otherwise.
			const ok = await ctx.ui.confirm(`Allow ${event.toolName}?`, message, { timeout: TIMEOUT_MS, signal: ctx.signal });
			if (ok !== true) return { block: true, reason: unanswered(asked) ? NO_ANSWER : "The user refused this." };
			if (browser !== null && (await waitForPage(ctx.signal))) return { block: true, reason: PAGE_BACK };
			// The user can take hours: a whole file written over what changed meanwhile would lose it, unseen on the card.
			// An edit only replaces the text it still finds.
			if ((event.toolName === "write" || isMake) && stamp(ctx.cwd, input.path) !== asIs) {
				return { block: true, reason: "Not written: the file changed while this waited for the user. Read it again, then do it again." };
			}
			deepFreeze(input);
			keepWritten(event, diff);
			return undefined;
		} catch (e) {
			// Fail closed: no decision means no execution.
			return { block: true, reason: `Approval failed: ${e}` };
		}
	});

	pi.on("tool_result", async (event: any) => {
		const patch = written.get(event.toolCallId);
		written.delete(event.toolCallId);
		// Last, so that the words of a document are looked at too.
		const content = withoutSecrets(event);
		const details = patch !== undefined && !event.isError ? { ...event.details, patch } : undefined;
		return content || details ? { ...(content && { content }), ...(details && { details }) } : undefined;
	});
}

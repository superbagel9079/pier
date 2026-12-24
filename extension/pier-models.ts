/**
 * Pier's models, loaded in every Pi Pier starts: its conversations, its agents, its model list, its sign-in window.
 *
 * - Accounts: a second key or sign-in for a provider, under a name of its own ("Anthropic (work)"). Each one is a copy
 *   of Pi's provider with an id of its own (`anthropic~work`), so auth.json keeps its credential apart and /login
 *   lists it.
 * - Roles: "Auto" (`pier/auto`) picks, for each request, the model of its role: the orchestrator's, or vision's for a
 *   message with an image. Pier's agents have theirs (`pier/worker`…). A role lists models in order: when one runs out
 *   (a limit, no credit, a key refused), the next one carries on. Never from a subscription to another subscription
 *   of the same provider: those limits are a person's, not an account's.
 *
 * Reads %APPDATA%\pier\roles.json (or PIER_ROLES), again whenever it changes. Pier writes it (Settings › Models).
 */
import { builtinProviders } from "@earendil-works/pi-ai/providers/all";
import { readFileSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

type Account = { id: string; base: string; name: string };
type Config = { accounts?: Account[]; roles?: Record<string, string[]> };

const FILE = process.env.PIER_ROLES || join(process.env.APPDATA || tmpdir(), "pier", "roles.json");
/** The roles of Pier's agents, each a model of its own (`pier/<role>`). */
const AGENT_ROLES = ["scout", "planner", "worker", "reviewer"];
const LEVELS = ["off", "minimal", "low", "medium", "high", "xhigh"];
/** How long a model that ran out is passed over, while another of its role can answer. */
const RESTING_MS = 30 * 60_000;

let cache: { stamp: number; config: Config } | undefined;

/** roles.json as it is now; nothing when it is missing or broken. */
export function config(): Config {
	try {
		const stamp = statSync(FILE).mtimeMs;
		if (cache?.stamp !== stamp) {
			cache = { stamp, config: JSON.parse(readFileSync(FILE, "utf8").replace(/^﻿/, "")) };
		}
		return cache.config;
	} catch {
		return {};
	}
}

/** The model a role names first (`pier/<role>` for an agent), when it names one. */
export function roleModel(role: string): string | undefined {
	return config().roles?.[role]?.length ? `pier/${role}` : undefined;
}

/** Why a failed request means its account is out for now: a limit, no credit, a key refused. Other failures: none. */
export function exhausted(error: string): string | undefined {
	if (/credit balance|insufficient_quota|quota exceeded|billing|available balance|out of budget|payment required|\b402\b/i.test(error)) {
		return "has no credit left";
	}
	if (/usage.?limit|rate.?limit|too many requests|(?<![a-z0-9])429(?![a-z0-9])|allowance/i.test(error)) return "hit its limit";
	if (/invalid.?(x-)?api.?key|authentication_error|unauthori[sz]ed|(?<![a-z0-9])401(?![a-z0-9])|token.*(expired|revoked)|permission_error/i.test(error)) {
		return "was refused";
	}
	return undefined;
}

const out = new Map<string, number>();
const keyOf = (m: { provider: string; id: string }) => `${m.provider}/${m.id}`;
const resting = (m: { provider: string; id: string }) => (out.get(keyOf(m)) ?? 0) > Date.now();
/** The provider an account copies, or the provider itself. */
const baseOf = (provider: string) => provider.split("~")[0];

function accountName(provider: string): string {
	return config().accounts?.find((a) => a.id === provider)?.name ?? provider;
}

/** A role's models that can answer now: known to Pi, with a credential. */
function chain(registry: any, role: string): any[] {
	return (config().roles?.[role] ?? [])
		.map((k) => {
			const i = k.indexOf("/");
			return i > 0 ? registry.find(k.slice(0, i), k.slice(i + 1)) : undefined;
		})
		.filter((m) => m && registry.hasConfiguredAuth(m));
}

/** Two subscriptions of one provider: never one in place of the other. */
function sameSubscription(registry: any, a: any, b: any): boolean {
	return baseOf(a.provider) === baseOf(b.provider) && registry.isUsingOAuth(a) && registry.isUsingOAuth(b);
}

/** The model after `failed` in its role that may carry on, if there is one. */
function next(registry: any, list: any[], failed: any): any | undefined {
	const at = list.findIndex((m) => keyOf(m) === keyOf(failed));
	return list.slice(at + 1).find((m) => !resting(m) && !sameSubscription(registry, failed, m));
}

/** Whether the conversation's last user message holds an image. */
function hasImage(messages: readonly any[]): boolean {
	for (let i = messages.length - 1; i >= 0; i--) {
		const m = messages[i];
		if (m?.role !== "user") continue;
		return Array.isArray(m.content) && m.content.some((c: any) => c?.type === "image");
	}
	return false;
}

function label(m: any): string {
	return `${accountName(m.provider)} › ${m.id}`;
}

/** The role's models `failed` is one of: vision's for a request with an image it was given, else the role's own. */
function chainOf(registry: any, model: string, failed: any, messages: readonly any[]): any[] {
	if (model === "auto" && hasImage(messages)) {
		const vision = chain(registry, "vision");
		if (vision.some((m) => keyOf(m) === keyOf(failed))) return vision;
	}
	return chain(registry, model === "auto" ? "orchestrator" : model);
}

/** The model after `failed` that may take a request up again; vision's models all out, the orchestrator's. */
function after(registry: any, model: string, failed: any, messages: readonly any[]): any | undefined {
	const then = next(registry, chainOf(registry, model, failed, messages), failed);
	return then ?? (model === "auto" ? next(registry, chain(registry, "orchestrator"), failed) : undefined);
}

/** The role a request of `model` goes to. */
function roleFor(model: string, request: any): string {
	if (model !== "auto") return model;
	return request.reason === "user" && hasImage(request.messages) && config().roles?.vision?.length ? "vision" : "orchestrator";
}

export default function (pi: any) {
	// Accounts: Pi's provider again, under the account's id and name, with models of its own. Read again before each
	// request: an account added while this Pi runs is known at once.
	const registered = new Set<string>();
	let providers: any[] | undefined;
	const syncAccounts = () => {
		for (const account of config().accounts ?? []) {
			if (registered.has(account.id) || !/^[a-z0-9-]+~[a-z0-9-]+$/.test(account.id)) continue;
			providers ??= builtinProviders() as any[];
			const base = providers.find((p) => p.id === account.base);
			if (!base) continue;
			const id = account.id;
			const mine = (list: readonly any[]) => list.map((m) => ({ ...m, provider: id }));
			pi.registerProvider({
				...base,
				id,
				name: account.name,
				getModels: () => mine(base.getModels()),
				getAllModels: () => mine(base.getAllModels()),
				filterModels: (list: any, credential: any) => mine(base.filterModels ? base.filterModels(list, credential) : list),
				filterAllModels: (list: any, credential: any) =>
					mine(base.filterAllModels ? base.filterAllModels(list, credential) : list),
			});
			registered.add(id);
		}
	};
	syncAccounts();

	// Roles: a model for each role set, routing to its models in order.
	const roles = config().roles ?? {};
	const routed = [
		...(roles.orchestrator?.length ? ["auto"] : []),
		...AGENT_ROLES.filter((r) => roles[r]?.length),
	];
	for (const model of routed) {
		pi.registerVirtualModel({
			provider: "pier",
			id: model,
			name: model === "auto" ? "Auto (Pier's roles)" : `Pier's ${model}`,
			thinkingLevels: LEVELS,
			async route(request: any, ctx: any) {
				syncAccounts();
				const registry = ctx.modelRegistry;
				const level = request.thinkingLevel;
				const role = roleFor(model, request);
				let list = chain(registry, role);
				if (!list.length && role === "vision") list = chain(registry, "orchestrator");
				if (!list.length) {
					throw new Error(`No model of the ${role} role can answer: choose one, or add a key, in Pier's Settings › Models.`);
				}
				if (request.reason === "retry" && request.failed) {
					const failed = request.failed.model;
					const why = exhausted(request.failed.message?.errorMessage ?? "");
					if (why) {
						out.set(keyOf(failed), Date.now() + RESTING_MS);
						const then = after(registry, model, failed, request.messages);
						if (then) {
							ctx.ui?.notify?.(`${label(failed)} ${why}: carrying on with ${label(then)}.`, "info");
							return { model: then, thinkingLevel: level };
						}
					}
					return { model: failed, thinkingLevel: request.failed.thinkingLevel ?? level };
				}
				const previous = request.previous?.model;
				if (request.reason !== "user" && previous && !resting(previous) && list.some((m) => keyOf(m) === keyOf(previous))) {
					return { model: previous, thinkingLevel: request.previous.thinkingLevel ?? level };
				}
				return { model: list.find((m) => !resting(m)) ?? list[0], thinkingLevel: level };
			},
		});
	}

	// The model told which one it is: on a model that routes, Pi names only "Auto", and the model cannot know.
	pi.on("before_agent_start", async (event: any, ctx: any) => {
		if (ctx.model?.provider !== "pier") return;
		syncAccounts();
		const registry = ctx.modelRegistry;
		const role = ctx.model.id === "auto" ? (event.images?.length && config().roles?.vision?.length ? "vision" : "orchestrator") : ctx.model.id;
		const list = chain(registry, role);
		const now = list.find((m) => !resting(m)) ?? list[0];
		if (!now || !event.systemPromptOptions?.sections) return;
		const then = list.filter((m) => m !== now).map(label);
		event.systemPromptOptions.sections["pier-model"] = [
			`You are ${now.name ?? now.id} (${now.provider}/${now.id}), reached through ${accountName(now.provider)}.`,
			`The user picked Pier's "Auto" model, which chooses the model of each request by role; this one is the ${role}'s.`,
			then.length ? `When it runs out, the ${role} carries on with: ${then.join(", ")}.` : "",
			"When asked which model you are, say so.",
		]
			.filter(Boolean)
			.join(" ");
	});

	// A failure Pi does not retry (no credit, a key refused): once Pi has settled, the next model of the role takes the
	// request up again.
	let pending: { failed: any; then: any; why: string } | undefined;
	pi.on("agent_end", async (event: any, ctx: any) => {
		pending = undefined;
		if (ctx.model?.provider !== "pier") return;
		const last = [...(event.messages ?? [])].reverse().find((m: any) => m?.role === "assistant");
		if (last?.stopReason !== "error") return;
		const why = exhausted(last.errorMessage ?? "");
		const registry = ctx.modelRegistry;
		const failed = last.provider && last.model ? registry.find(last.provider, last.model) : undefined;
		if (!why || !failed) return;
		out.set(keyOf(failed), Date.now() + RESTING_MS);
		const then = after(registry, ctx.model.id, failed, event.messages ?? []);
		if (then) pending = { failed, then, why };
	});
	pi.on("agent_settled", async (event: any, ctx: any) => {
		const p = pending;
		pending = undefined;
		if (!p || event.aborted) return;
		ctx.ui?.notify?.(`${label(p.failed)} ${p.why}: carrying on with ${label(p.then)}.`, "info");
		pi.sendMessage(
			{ customType: "pier-account", content: `(${label(p.failed)} ${p.why}. Carry on with the request above.)`, display: false },
			{ triggerTurn: true },
		);
	});
}

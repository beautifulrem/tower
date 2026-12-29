#!/usr/bin/env node
/**
 * tower-goal generic ACP bridge: runs any Agent Client Protocol agent
 * (Claude Code, Codex CLI, Gemini CLI, OpenCode, or custom ACP adapters)
 * behind Pi's RPC protocol, so Tower supervises every engine uniformly.
 *
 * Trust Gate invariants (`docs/18-evolution-roadmap.md` P1.1):
 * - Engine profiles (`engines.ts`) apply strict built-in disabling / sandbox
 *   confinement per engine and classify each engine's trust level (`full_s2`,
 *   `restricted_s2`, `experimental`).
 * - `session/request_permission` fails closed via `evaluatePermission`: only
 *   Tower's 7 registered MCP tools (`mcp__tower__*`) are allowed; any attempt
 *   to invoke a built-in or non-Tower tool is rejected AND emitted as an
 *   audit event (`tower_trust_gate_denied`) to Tower's trace.
 * - All 7 tools (`read`, `write`, `edit`, `bash`, `ask_user`, `log`, `submit`)
 *   run via this script's `--mcp` server under the goal's Seatbelt profile,
 *   contract scope fence, and structured shell policy.
 *
 * Modes:
 *   acp.ts [pi flags]   the bridge: Pi RPC on stdio, the ACP agent as a child
 *   acp.ts --mcp        the MCP server the agent starts; talks to the bridge
 *                       over a Unix socket (TOWER_BRIDGE_SOCKET)
 *   acp.ts --version
 */

import { spawn } from "node:child_process";
import { closeSync, constants, existsSync, lstatSync, mkdirSync, mkdtempSync, openSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { type Socket, connect, createServer } from "node:net";
import { tmpdir } from "node:os";
import { dirname, isAbsolute, join } from "node:path";
import { StringDecoder } from "node:string_decoder";
import { fileURLToPath } from "node:url";

import { ACP_TOOLS, type ImageInput, type Json, buildPromptBlocks, parseImages } from "./acp_tools.ts";
import { engineProfile } from "./engines.ts";
import {
	TEXT,
	checkBash,
	checkRead,
	checkWrite,
	declinedCommand,
	declinedWrite,
	evaluatePermission,
	isAllow,
	langOf,
	loadContract,
	resolveThroughLinks,
	sandboxed,
	scrubEnv,
} from "./policy.ts";
import { sandboxedOperations } from "./sandboxfs.ts";

const VERSION = "tower-acp-bridge 0.2";
const TOWER_MCP_SERVER_NAME = "tower";

interface QueuedTurn {
	message: string;
	images: ImageInput[];
}

/**
 * Calls `onLine` with each record of `stream`: one per LF, and nothing else
 * ends one (F-033). JSON text never holds a raw LF, but it does hold U+2028
 * and U+2029 unescaped (JSON.stringify, serde_json), which Node's readline
 * takes for line ends: a record cut there is unreadable and was dropped.
 * A CR before the LF is dropped, a last record without its LF still counts,
 * and a character split across two chunks arrives whole.
 */
function lines(stream: NodeJS.ReadableStream, onLine: (line: string) => void) {
	const decoder = new StringDecoder("utf8");
	let rest = "";
	const take = (text: string, end: boolean) => {
		const parts = (rest + text).split("\n");
		rest = end ? "" : (parts.pop() ?? "");
		for (const part of parts) {
			const l = part.endsWith("\r") ? part.slice(0, -1) : part;
			if (l.trim()) onLine(l);
		}
	};
	stream.on("data", (chunk: Buffer | string) => take(typeof chunk === "string" ? chunk : decoder.write(chunk), false));
	stream.on("end", () => take(decoder.end(), true));
}

function parse(line: string): Json | null {
	try {
		return JSON.parse(line) as Json;
	} catch {
		return null;
	}
}

function realOrSelf(p: string): string {
	try {
		return realpathSync(p);
	} catch {
		return p;
	}
}

// ---- MCP server (runs inside the agent's process tree) -------------------

const WORKSPACE = realOrSelf(process.env.TOWER_WORKSPACE ?? process.cwd());
const PROFILE = process.env.TOWER_SANDBOX_PROFILE;
const AGENT_TMP = process.env.TOWER_TMP;
const ATTACHMENTS_DIR = process.env.TOWER_ATTACHMENTS_DIR;
const LANG = langOf(process.env.TOWER_LANG);
const NETWORK = process.env.TOWER_NETWORK === "1";

function allowedReadRoots(): string[] {
	return [
		WORKSPACE,
		...(AGENT_TMP ? [realOrSelf(AGENT_TMP)] : []),
		...(ATTACHMENTS_DIR ? [realOrSelf(ATTACHMENTS_DIR)] : []),
	];
}

function toAbs(raw: string): string {
	return isAbsolute(raw) ? raw : `${WORKSPACE}/${raw}`;
}

function absolute(raw: string): string {
	return resolveThroughLinks(toAbs(raw));
}

/** A request to the bridge over the socket, answered by `id`. */
function bridgeClient(path: string) {
	const sock: Socket = connect(path);
	const pending = new Map<number, (v: Json) => void>();
	let next = 1;
	lines(sock, (l) => {
		const m = parse(l);
		const resolveFn = m && pending.get(m.id as number);
		if (m && resolveFn) {
			pending.delete(m.id as number);
			resolveFn(m);
		}
	});
	return {
		send(msg: Json): void {
			sock.write(`${JSON.stringify(msg)}\n`);
		},
		ask(msg: Json): Promise<Json> {
			const id = next++;
			return new Promise((res) => {
				pending.set(id, res);
				sock.write(`${JSON.stringify({ ...msg, id })}\n`);
			});
		},
	};
}

function runBash(command: string, timeoutSecs: number): Promise<{ text: string; error: boolean }> {
	return new Promise((res) => {
		const env = scrubEnv(process.env as Record<string, string | undefined>, NETWORK);
		if (AGENT_TMP) env.TMPDIR = AGENT_TMP;
		const shell = PROFILE ? sandboxed(command, PROFILE) : command;
		const child = spawn("/bin/bash", ["-c", shell], { cwd: WORKSPACE, env, detached: true });
		const chunks: Buffer[] = [];
		let size = 0;
		const keep = (b: Buffer) => {
			chunks.push(b);
			size += b.length;
			while (size > 64 * 1024 && chunks.length > 1) size -= (chunks.shift() as Buffer).length;
		};
		child.stdout.on("data", keep);
		child.stderr.on("data", keep);
		const timer = setTimeout(() => {
			try {
				process.kill(-(child.pid as number), "SIGKILL");
			} catch {
				child.kill("SIGKILL");
			}
		}, Math.min(Math.max(timeoutSecs, 1), 600) * 1000);
		child.on("close", (code, signal) => {
			clearTimeout(timer);
			const out = Buffer.concat(chunks).toString("utf8").slice(-30_000);
			const tail = signal ? `\n(killed: ${signal}${signal === "SIGKILL" ? ", timed out" : ""})` : `\n(exit code ${code})`;
			res({ text: (out || "(no output)") + tail, error: code !== 0 });
		});
	});
}

async function mcpServer() {
	const socketPath = process.env.TOWER_BRIDGE_SOCKET;
	if (!socketPath) throw new Error("TOWER_BRIDGE_SOCKET is not set");
	const bridge = bridgeClient(socketPath);
	const contract = loadContract(process.env.TOWER_CONTRACT);
	const ops = PROFILE ? sandboxedOperations(PROFILE) : null;
	const readFile = (p: string) => (ops ? ops.read.readFile(p) : Promise.resolve(readFileSync(p)));
	const writeFile = async (p: string, content: string) => {
		if (ops) {
			await ops.write.mkdir(dirname(p));
			await ops.write.writeFile(p, content);
		} else {
			let st: ReturnType<typeof lstatSync> | null = null;
			try {
				st = lstatSync(p);
			} catch (e) {
				if ((e as NodeJS.ErrnoException).code !== "ENOENT") throw e;
			}
			if (st) {
				if (st.isSymbolicLink()) throw Object.assign(new Error("refusing to write through symbolic link"), { code: "ELOOP" });
				if (!st.isFile()) throw Object.assign(new Error("not a regular file"), { code: "ENOTREG" });
			}
			mkdirSync(dirname(p), { recursive: true });
			const fd = openSync(p, constants.O_WRONLY | constants.O_CREAT | constants.O_TRUNC | (constants.O_NOFOLLOW ?? 0));
			try {
				writeFileSync(fd, content);
			} finally {
				closeSync(fd);
			}
		}
	};
	/** The approval's answer: none when no one answered (the question was closed, or its time ran out). */
	const approve = async (tool: string, target: string, reason: string): Promise<string | undefined> => {
		const r = await bridge.ask({ type: "approval", tool, target, reason });
		return r.answer as string | undefined;
	};
	const gateWrite = async (
		tool: string,
		raw: string,
	): Promise<{ allowed: true; path: string } | { allowed: false; reason: string }> => {
		const input = toAbs(raw);
		const policyPath = resolveThroughLinks(input);
		const opPath = resolveThroughLinks(input, 40, false);
		const { verdict, rel } = checkWrite(contract.scope, WORKSPACE, policyPath, contract.autonomy);
		if (verdict === "allowed") return { allowed: true, path: opPath };
		if (verdict === "outside_workspace") return { allowed: false, reason: `${raw} is outside this goal's workspace (${WORKSPACE}).` };
		const choice = await approve(tool, rel, TEXT[verdict][LANG]);
		return isAllow(choice) ? { allowed: true, path: opPath } : { allowed: false, reason: declinedWrite(verdict, rel, choice) };
	};

	async function call(name: string, args: Json): Promise<{ text: string; error?: boolean; stop?: boolean }> {
		switch (name) {
			case "read": {
				const abs = absolute(String(args.path ?? ""));
				if (!PROFILE && !checkRead(allowedReadRoots(), abs)) {
					return { text: `${args.path} is outside this goal's workspace.`, error: true };
				}
				const all = (await readFile(abs)).toString("utf8").split("\n");
				const from = Math.max(1, Number(args.offset ?? 1));
				const count = Math.min(Number(args.limit ?? 2000), 2000);
				const shown = all.slice(from - 1, from - 1 + count).map((l, i) => `${String(from + i).padStart(6)}\t${l}`);
				const more = from - 1 + count < all.length ? `\n(${all.length - (from - 1 + count)} more lines; use offset)` : "";
				return { text: shown.join("\n") + more };
			}
			case "write": {
				const gated = await gateWrite("write", String(args.path ?? ""));
				if (!gated.allowed) return { text: gated.reason, error: true };
				await writeFile(gated.path, String(args.content ?? ""));
				return { text: `Wrote ${args.path}.` };
			}
			case "edit": {
				const gated = await gateWrite("edit", String(args.path ?? ""));
				if (!gated.allowed) return { text: gated.reason, error: true };
				let text = (await readFile(gated.path)).toString("utf8");
				for (const e of (args.edits as Array<{ oldText: string; newText: string }>) ?? []) {
					const n = text.split(e.oldText).length - 1;
					if (n !== 1) {
						return { text: `oldText must occur exactly once in ${args.path}; it occurs ${n} times.`, error: true };
					}
					text = text.replace(e.oldText, () => e.newText);
				}
				await writeFile(gated.path, text);
				return { text: `Edited ${args.path}.` };
			}
			case "bash": {
				const command = String(args.command ?? "");
				const v = checkBash(command, contract.autonomy);
				if (v.action === "ask") {
					const choice = await approve("bash", command, v.reason[LANG]);
					if (!isAllow(choice)) return { text: declinedCommand(v.reason, choice), error: true };
				}
				return runBash(command, Number(args.timeout ?? 120));
			}
			case "ask_user": {
				const r = await bridge.ask({ type: "question", question: args.question, options: args.options ?? [], why: args.why ?? "" });
				const answer = r.answer as string | undefined;
				return {
					text:
						answer === undefined || answer.trim() === ""
							? 'The human did not answer. Continue with your best judgement and record it with log(kind: "assumption").'
							: `The human answered: ${answer}`,
				};
			}
			case "log":
				return { text: "Logged." };
			case "submit": {
				const blocked = String(args.outcome ?? "done").toLowerCase() === "blocked";
				return {
					text: blocked
						? "Blocked report received. Tower will pause this goal and ask the human for guidance. Stop now; do not continue unless asked."
						: "Submitted. Tower will verify the criteria in a clean checkout. Stop now; do not continue unless asked.",
					stop: true,
				};
			}
			default:
				return { text: `Unknown tool ${name}`, error: true };
		}
	}

	const out = (m: Json) => process.stdout.write(`${JSON.stringify({ jsonrpc: "2.0", ...m })}\n`);
	let calls = 0;
	lines(process.stdin, async (l) => {
		const m = parse(l);
		if (!m || typeof m.method !== "string") return;
		const id = m.id;
		const params = (m.params ?? {}) as Json;
		if (m.method === "initialize") {
			out({
				id,
				result: {
					protocolVersion: params.protocolVersion ?? "2025-06-18",
					capabilities: { tools: {} },
					serverInfo: { name: TOWER_MCP_SERVER_NAME, version: VERSION },
				},
			});
		} else if (m.method === "tools/list") {
			out({ id, result: { tools: ACP_TOOLS } });
		} else if (m.method === "tools/call") {
			const name = String(params.name ?? "");
			const args = (params.arguments ?? {}) as Json;
			const callId = `tower_${process.pid}_${++calls}`;
			bridge.send({ type: "tool_start", callId, name, args });
			let r: { text: string; error?: boolean; stop?: boolean };
			try {
				r = await call(name, args);
			} catch (e) {
				r = { text: e instanceof Error ? e.message : String(e), error: true };
			}
			// The agent gets the result only once the bridge has the call's end: the bridge reads this socket and the
			// agent's output separately, and a hand-in it read after the prompt's end was a run that stopped without
			// one (Tower reminded the agent, which worked and was priced again).
			await bridge.ask({ type: "tool_end", callId, name, text: r.text, error: !!r.error });
			out({ id, result: { content: [{ type: "text", text: r.text }], isError: !!r.error } });
		} else if (id !== undefined) {
			if (m.method === "ping") out({ id, result: {} });
			else out({ id, error: { code: -32601, message: `unknown method ${m.method}` } });
		}
	});
}

// ---- the bridge: Pi RPC outside, ACP inside --------------------------------

function flag(name: string): string | undefined {
	const i = process.argv.indexOf(name);
	return i >= 0 ? process.argv[i + 1] : undefined;
}

/** The ACP session id saved in `file`, when it is this bridge's session for `engineId`. */
function savedSessionId(file: string, engineId: string): string | undefined {
	try {
		const saved = JSON.parse(readFileSync(file, "utf8")) as { sessionId?: unknown; engine?: unknown };
		const own = typeof saved.sessionId === "string" && saved.sessionId !== "" && (saved.engine ?? engineId) === engineId;
		return own ? (saved.sessionId as string) : undefined;
	} catch {
		return undefined;
	}
}

/** A new session file in `dir`, never one that exists. */
function newSessionFile(dir: string, engineId: string): string {
	const stamp = Date.now();
	for (let n = 0; ; n++) {
		const file = join(dir, `acp-${engineId}-${stamp}${n ? `-${n}` : ""}.json`);
		if (!existsSync(file)) return file;
	}
}

async function bridgeMain() {
	const agentCommand = process.env.TOWER_ACP_AGENT;
	if (!agentCommand) throw new Error("TOWER_ACP_AGENT is not set");
	const engine = engineProfile(process.env.TOWER_ENGINE);
	const sessionDir = flag("--session-dir") ?? tmpdir();
	const resumeFile = flag("--session");
	const model = flag("--model");
	const appendPrompt = flag("--append-system-prompt");
	mkdirSync(sessionDir, { recursive: true });

	const emit = (m: Json) => process.stdout.write(`${JSON.stringify(m)}\n`);
	const respond = (id: unknown, command: string, data: Json = {}, success = true, error?: string) =>
		emit({ id, type: "response", command, success, data, ...(error ? { error } : {}) });

	const dialogs = new Map<string, (answer: string | undefined) => void>();
	let dialogSeq = 0;
	const dialog = (method: "select" | "input", title: string, options: string[]): Promise<string | undefined> => {
		const id = `acp-ui-${++dialogSeq}`;
		return new Promise((res) => {
			dialogs.set(id, res);
			emit({ type: "extension_ui_request", id, method, title, options });
		});
	};

	const socketPath = join(mkdtempSync(join(tmpdir(), "tower-")), "bridge.sock");
	const server = createServer((sock) => {
		// A server that went away before its answer: nobody waits for it, and the run goes on.
		sock.on("error", () => {});
		lines(sock, async (l) => {
			const m = parse(l);
			if (!m) return;
			const reply = (answer: string | undefined) => sock.write(`${JSON.stringify({ id: m.id, answer })}\n`);
			switch (m.type) {
				case "tool_start":
					emit({ type: "tool_execution_start", toolCallId: m.callId, toolName: m.name, args: m.args });
					break;
				case "tool_end":
					emit({
						type: "tool_execution_end",
						toolCallId: m.callId,
						toolName: m.name,
						result: { content: [{ type: "text", text: m.text }] },
						isError: m.error,
					});
					if (m.name === "submit" && !m.error) submitted = true;
					// Written: the MCP server may now answer the agent.
					reply(undefined);
					break;
				case "approval":
					reply(
						await dialog(
							"select",
							`tower:${JSON.stringify({ tower: "approval", tool: m.tool, target: m.target, reason: m.reason })}`,
							[TEXT.allow[LANG], TEXT.deny[LANG]],
						),
					);
					break;
				case "question":
					reply(
						await dialog(
							"input",
							`tower:${JSON.stringify({ tower: "question", question: m.question, options: m.options, why: m.why })}`,
							[],
						),
					);
					break;
			}
		});
	});
	await new Promise<void>((res) => server.listen(socketPath, res));
	const cleanup = () => {
		try {
			server.close();
			rmSync(dirname(socketPath), { recursive: true, force: true });
		} catch {
			// gone
		}
	};
	process.on("exit", cleanup);

	const agent = spawn("/bin/sh", ["-c", agentCommand], {
		cwd: WORKSPACE,
		env: { ...process.env, ...engine.envOverrides },
		stdio: ["pipe", "pipe", "inherit"],
	});
	agent.on("exit", (code) => {
		cleanup();
		process.exit(code ?? 1);
	});
	const pending = new Map<number, { resolve: (v: Json) => void; reject: (e: Error) => void }>();
	let rpcId = 0;
	const send = (m: Json) => agent.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", ...m })}\n`);
	const request = (method: string, params: Json): Promise<Json> =>
		new Promise((res, rej) => {
			const id = ++rpcId;
			pending.set(id, { resolve: res, reject: rej });
			send({ id, method, params });
		});

	let sessionId: string | null = null;
	let busy = false;
	let submitted = false;
	// What the agent reported this process spent, in USD; null until it reports
	// a number: a cost it never gave is unknown, not $0 (F-039).
	let cost: number | null = null;
	// Whether `cost` may leave out a prompt: one under way, or one cut short
	// (cancelled) that the agent did not price after the cancel. The Claude
	// Code adapter prices a prompt when it ends, so a prompt stopped in the
	// middle is never in its count (F-039, review round 1).
	let costPending = false;
	let cancelled = false;
	let pricedSinceCancel = false;
	// The prompt under way, settled however it ends.
	let prompting: Promise<void> | null = null;
	let text = "";
	let loading = false;
	let unauthorizedAttempts = 0;
	const queue: QueuedTurn[] = [];

	lines(agent.stdout, (l) => {
		const m = parse(l);
		if (!m) return;
		if (m.id !== undefined && m.method === undefined) {
			const p = pending.get(m.id as number);
			if (!p) return;
			pending.delete(m.id as number);
			if (m.error) p.reject(new Error((m.error as Json).message as string));
			else p.resolve((m.result ?? {}) as Json);
			return;
		}
		const params = (m.params ?? {}) as Json;
		if (m.method === "session/update") {
			const u = (params.update ?? {}) as Json;
			if (u.sessionUpdate === "usage_update") {
				// Also while a saved session loads: a count it restores is Tower's
				// baseline for this run, not this run's spend.
				const c = (u.cost ?? {}) as Json;
				if (typeof c.amount === "number" && (c.currency ?? "USD") === "USD") {
					cost = c.amount;
					if (cancelled) pricedSinceCancel = true;
				}
				return;
			}
			if (loading) return;
			if (u.sessionUpdate === "agent_message_chunk") {
				const c = (u.content ?? {}) as Json;
				if (c.type === "text") {
					text += String(c.text ?? "");
					emit({ type: "message_update", assistantMessageEvent: { type: "text_delta", delta: c.text } });
				}
			}
			return;
		}
		if (m.method === "session/request_permission") {
			const decision = evaluatePermission(params, TOWER_MCP_SERVER_NAME);
			send({ id: m.id, result: { outcome: decision.outcome } });
			if (!decision.allowed) {
				unauthorizedAttempts++;
				emit({
					type: "tower_trust_gate_denied",
					engine: engine.id,
					trustLevel: engine.trustLevel,
					tool: decision.toolName,
					reason: decision.reason,
					attempts: unauthorizedAttempts,
				});
			}
			return;
		}
		if (m.id !== undefined) send({ id: m.id, error: { code: -32601, message: `Tower does not offer ${m.method}` } });
	});

	const init = await request("initialize", {
		protocolVersion: 1,
		clientCapabilities: { fs: { readTextFile: false, writeTextFile: false }, terminal: false },
	});
	const agentCaps = (init.agentCapabilities ?? {}) as Json;
	const canLoad = !!agentCaps.loadSession;
	// The session to resume: only a saved session of this bridge for this
	// engine, with an agent that loads sessions. Any other file (Pi's
	// transcript, another engine's session) is not ours to read as a session
	// or to write: the run gets a new session in a file of its own, and
	// get_state says so (Tower then briefs it).
	const saved = resumeFile && canLoad ? savedSessionId(resumeFile, engine.id) : undefined;
	let sessionFile = saved && resumeFile ? resumeFile : newSessionFile(sessionDir, engine.id);
	const promptCaps = (agentCaps.promptCapabilities ?? {}) as Json;
	const supportsImageBlocks = promptCaps.image !== false;

	const towerEnv = Object.entries(process.env)
		.filter(([k]) => k.startsWith("TOWER_"))
		.map(([name, value]) => ({ name, value: String(value) }));
	const mcpServers = [
		{
			name: TOWER_MCP_SERVER_NAME,
			command: process.execPath,
			args: [fileURLToPath(import.meta.url), "--mcp"],
			env: [...towerEnv, { name: "TOWER_BRIDGE_SOCKET", value: socketPath }, { name: "PATH", value: process.env.PATH ?? "" }],
		},
	];
	const meta = engine.buildSessionMeta({ model, appendPrompt, serverName: TOWER_MCP_SERVER_NAME });

	// One session, however many commands arrive while it starts.
	let starting: Promise<void> | null = null;
	function ensureSession(): Promise<void> {
		starting ??= startSession().catch((e) => {
			starting = null;
			throw e;
		});
		return starting;
	}

	async function startSession() {
		if (sessionId) return;
		if (saved) {
			try {
				loading = true;
				await request("session/load", { sessionId: saved, cwd: WORKSPACE, mcpServers, _meta: meta });
				loading = false;
				sessionId = saved;
				return;
			} catch {
				loading = false;
				// What it reported while loading was the saved session's, not the
				// new session's: the new one starts from nothing (F-039).
				cost = null;
				// The agent could not load it: the saved session stays as it was.
				sessionFile = newSessionFile(sessionDir, engine.id);
			}
		}
		const r = await request("session/new", { cwd: WORKSPACE, mcpServers, _meta: meta });
		sessionId = r.sessionId as string;
		writeFileSync(sessionFile, JSON.stringify({ sessionId, engine: engine.id, trustLevel: engine.trustLevel }), { flag: "wx" });
	}

	async function turn(first: QueuedTurn) {
		busy = true;
		submitted = false;
		emit({ type: "agent_start" });
		let next: QueuedTurn | undefined = first;
		while (next !== undefined) {
			emit({ type: "turn_start" });
			text = "";
			let stopReason = "end_turn";
			let error: string | undefined;
			costPending = true;
			cancelled = false;
			pricedSinceCancel = false;
			try {
				const prompt = buildPromptBlocks(next.message, next.images, supportsImageBlocks, allowedReadRoots(), absolute);
				const sent = request("session/prompt", { sessionId, prompt });
				prompting = sent.then(
					() => undefined,
					() => undefined,
				);
				const r = await sent;
				stopReason = String(r.stopReason ?? "end_turn");
				const usage = ((r._meta ?? {}) as Json).usage as Json | undefined;
				if (usage && typeof usage.costUsd === "number") {
					cost = usage.costUsd;
					if (cancelled) pricedSinceCancel = true;
				}
			} catch (e) {
				stopReason = "error";
				error = e instanceof Error ? e.message : String(e);
			}
			prompting = null;
			// A prompt that ran to its end was priced as the agent prices it; one
			// cut short is priced only if the agent said so after the cancel.
			costPending = cancelled && !pricedSinceCancel;
			emit({
				type: "message_end",
				message: {
					role: "assistant",
					content: [{ type: "text", text }],
					stopReason: stopReason === "error" ? "error" : "stop",
					...(error ? { errorMessage: error } : {}),
				},
			});
			emit({ type: "turn_end", message: {}, toolResults: [] });
			next = submitted || stopReason === "cancelled" ? undefined : queue.shift();
		}
		emit({ type: "agent_end", messages: [], willRetry: false });
		emit({ type: "agent_settled", aborted: false });
		busy = false;
	}

	// Busy from the moment a turn is asked for: a steer that arrives while
	// the session is still starting is queued, not a second turn loop.
	async function startTurn(id: unknown, t: string, payload: QueuedTurn) {
		busy = true;
		try {
			await ensureSession();
		} catch (e) {
			busy = false;
			throw e;
		}
		respond(id, t, { disposition: "started" });
		void turn(payload);
	}

	lines(process.stdin, async (l) => {
		const cmd = parse(l);
		if (!cmd) return;
		const t = String(cmd.type ?? "");
		const id = cmd.id;
		try {
			switch (t) {
				case "get_state":
					// The session starts first, so the file reported is the one in
					// use: not a saved session that turned out not to load. A start
					// that fails is reported by the prompt that needs it.
					await ensureSession().catch(() => undefined);
					respond(id, t, {
						sessionFile,
						sessionId: sessionId ?? "",
						isStreaming: busy,
						engine: engine.id,
						trustLevel: engine.trustLevel,
						unauthorizedToolAttempts: unauthorizedAttempts,
					});
					break;
				case "get_session_stats":
					respond(id, t, { cost, costPending, unauthorizedToolAttempts: unauthorizedAttempts });
					break;
				case "get_available_models":
					respond(id, t, { models: [] });
					break;
				case "prompt":
					await startTurn(id, t, { message: String(cmd.message ?? ""), images: parseImages(cmd.images) });
					break;
				case "steer":
				case "follow_up": {
					const payload: QueuedTurn = { message: String(cmd.message ?? ""), images: parseImages(cmd.images) };
					if (busy) {
						queue.push(payload);
						respond(id, t, { disposition: "queued" });
					} else {
						await startTurn(id, t, payload);
					}
					break;
				}
				case "abort": {
					queue.length = 0;
					const under = prompting;
					if (under) cancelled = true;
					if (sessionId) send({ method: "session/cancel", params: { sessionId } });
					// A moment for the prompt to end, so a price the agent gives
					// for it is in the count Tower reads next.
					if (under) await Promise.race([under, new Promise((r) => setTimeout(r, 2000).unref())]);
					respond(id, t);
					break;
				}
				case "extension_ui_response": {
					const resolveFn = dialogs.get(String(cmd.id));
					if (resolveFn) {
						dialogs.delete(String(cmd.id));
						resolveFn(cmd.cancelled ? undefined : (cmd.value as string | undefined) ?? (cmd.confirmed ? "yes" : undefined));
					}
					break;
				}
				default:
					respond(id, t, {}, false, `unsupported command ${t}`);
			}
		} catch (e) {
			respond(id, t, {}, false, e instanceof Error ? e.message : String(e));
		}
	});
	process.stdin.on("end", () => agent.kill("SIGTERM"));
}

if (process.argv.includes("--version")) {
	console.log(VERSION);
} else if (process.argv.includes("--mcp")) {
	mcpServer().catch((e) => {
		console.error(e);
		process.exit(1);
	});
} else {
	bridgeMain().catch((e) => {
		console.error(e instanceof Error ? e.message : e);
		process.exit(1);
	});
}

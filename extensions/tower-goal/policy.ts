/**
 * Pure policy for the tower-goal extension: the contract's scope fence,
 * structured shell-parser autonomy matrix (`docs/11` §11.2, `docs/18` P1.3),
 * and the ACP Engine Onboarding Trust Gate (`docs/18` P1.1).
 * No Pi imports, so it can be tested directly with `node --test`.
 */

import { lstatSync, readFileSync, readlinkSync } from "node:fs";

import { type Pipeline, type SimpleCommand, parseShell } from "./shell_parse.ts";

export type Autonomy = "cautious" | "standard" | "autonomous";

export interface Scope {
	include: string[];
	exclude: string[];
	readonly: string[];
}

/** The part of the contract file the gates go by; `scope` is null when the file could not be read. */
export interface ContractFile {
	autonomy: Autonomy;
	scope: Scope | null;
}

export type WriteVerdict = "allowed" | "outside_scope" | "excluded" | "readonly" | "unreadable" | "ci_config" | "outside_workspace";

/** The human's interface language (Tower passes it as `TOWER_LANG`). */
export type Lang = "zh" | "en";

/** Text shown to the human, in both languages. */
export interface Text {
	zh: string;
	en: string;
}

export function langOf(code: string | undefined): Lang {
	return code?.trim().toLowerCase().startsWith("zh") ? "zh" : "en";
}

/** Approval options and the reasons a write is gated. */
export const TEXT = {
	allow: { zh: "允许", en: "Allow" },
	deny: { zh: "拒绝", en: "Deny" },
	// What the agent asks to do, in words (as the commands' reasons below are): the approval's code block is the path alone.
	readonly: { zh: "写入合同设为只读的路径", en: "write to a path the contract makes read-only" },
	excluded: { zh: "写入合同排除的路径", en: "write to a path the contract excludes" },
	outside_scope: { zh: "写入合同范围围栏之外的路径", en: "write to a path outside the contract's scope fence" },
	unreadable: { zh: "写入一个路径，而合同读不出来，不知道是否允许", en: "write to a path while the contract cannot be read, so whether it allows it is unknown" },
	ci_config: { zh: "修改 CI 配置", en: "change CI configuration" },
} satisfies Record<string, Text>;

/** What the person wrote below the option they chose (the answer's other lines), as the agent hears it. */
function theirWords(choice: string | undefined): string {
	const words = choice?.split("\n").slice(1).join("\n");
	return words ? ` They said: ${words}\n` : " ";
}

/**
 * What the agent is told when a gated write is not allowed: the write it asked for, in the dialog's words, the path,
 * and the way on. The reasons above are verb phrases so this reads as a sentence (review 22: one copy here, not one per
 * bridge). `choice` is the dialog's answer: none when no one answered (Tower closed the question as the run stopped, or
 * the dialog's time ran out), and then the agent is told so, never that a person said no (review 23).
 */
export function declinedWrite(verdict: Exclude<WriteVerdict, "allowed" | "outside_workspace">, rel: string, choice: string | undefined): string {
	const what = `${TEXT[verdict].en}: ${rel}`;
	const said = choice === undefined ? `No one answered whether you may ${what}, so it was not written` : `The human declined to let you ${what}`;
	return `${said}.${theirWords(choice)}Stay inside the contract's scope or ask_user.`;
}

/**
 * What the agent is told when a command is not allowed: whether a person said no, why Tower asked (a reason may hold its
 * own brackets, so it follows a colon rather than sitting in a second pair), and the way on.
 */
export function declinedCommand(reason: Text, choice: string | undefined): string {
	const said = choice === undefined ? "No one answered whether this command may run, so it did not run" : "The human declined this command";
	return `${said}. Tower asked because of: ${reason.en}.${theirWords(choice)}Find another way or ask_user.`;
}

/** Whether a dialog answer allows, in either language (the human may have switched). */
export function isAllow(choice: string | undefined): boolean {
	return choice === TEXT.allow.zh || choice === TEXT.allow.en;
}

/**
 * Converts a glob (`**`, `*`, `?`, `[a-z]`, `{a,b}`, `\\x`) to an anchored regular expression that matches what
 * tower-core's globset matches (`scope_cases.json` holds both to it), and throws on a malformed one. `*` and `?` stay
 * inside one directory unless `crossing`.
 */
export function globToRegExp(glob: string, crossing = false): RegExp {
	const any = crossing ? "." : "[^/]";
	const literal = (c: string) => c.replace(/[\\^$.*+?()[\]{}|/-]/, "\\$&");
	let re = "";
	let depth = 0;
	let start = true; // at the start of the pattern or of a `{}` branch
	for (let i = 0; i < glob.length; i++) {
		const c = glob[i];
		const first = start;
		start = false;
		if (c === "*" && glob[i + 1] === "*") {
			const before = first || glob[i - 1] === "/";
			const next = glob[i + 2];
			i++;
			if (glob === "**/") return /^/; // globset reads it as `**`
			if (before && next === "/") {
				// `**/` matches zero or more directories.
				re += "(?:.*/)?";
				i++;
			} else if (before && (next === undefined || (!first && depth > 0 && ",}".includes(next)))) re += ".*";
			else re += `${any}*`;
		} else if (c === "*") re += `${any}*`;
		else if (c === "?") re += any;
		else if (c === "[") {
			const negated = "!^".includes(glob[i + 1] ?? " ");
			const from = i + (negated ? 2 : 1);
			// A `]` that comes first is a member, not the end.
			const end = glob.indexOf("]", from + 1);
			if (end === -1) throw new Error(`unclosed [ in ${glob}`);
			const members = glob.slice(from, end).replace(/[\\\]^[]/g, "\\$&");
			re += `${crossing ? "" : "(?!/)"}[${negated ? "^" : ""}${members}]`;
			i = end;
		} else if (c === "{") {
			re += "(?:";
			depth++;
			start = true;
		} else if (c === "}") {
			if (depth-- === 0) throw new Error(`unopened } in ${glob}`);
			re += ")";
		} else if (c === "," && depth > 0) {
			re += "|";
			start = true;
		} else if (c === "\\") {
			if (++i === glob.length) throw new Error(`nothing after \\ in ${glob}`);
			re += literal(glob[i]);
		} else re += literal(c);
	}
	if (depth > 0) throw new Error(`unclosed { in ${glob}`);
	return new RegExp(`^(?:${re})$`, "s");
}

/** Whether one of a protected list's patterns matches: read widely, so a write is asked about rather than let through. */
function isProtected(globs: string[], rel: string): boolean {
	return globs.some((g) => globToRegExp(g, true).test(rel));
}

/**
 * Reads the contract Tower wrote for this run. One that is missing, cut short or not a contract widens nothing: commands
 * are gated as in cautious mode, and no write counts as inside a scope nobody could read.
 */
export function loadContract(path: string | undefined): ContractFile {
	if (!path) return { autonomy: "standard", scope: { include: [], exclude: [], readonly: [] } };
	try {
		const contract = JSON.parse(readFileSync(path, "utf8"));
		const { autonomy = "standard", scope = {} } = contract;
		if (![contract, scope].every((o) => typeof o === "object" && !Array.isArray(o))) throw new Error("not a contract");
		const { include = [], exclude = [], readonly = [] } = scope;
		if (!["cautious", "standard", "autonomous"].includes(autonomy)) throw new Error(`unknown autonomy ${autonomy}`);
		for (const globs of [include, exclude, readonly]) {
			if (!Array.isArray(globs) || !globs.every((g) => typeof g === "string")) throw new Error("a scope list is not a list of patterns");
			for (const g of globs) globToRegExp(g);
		}
		return { autonomy, scope: { include, exclude, readonly } };
	} catch {
		return { autonomy: "cautious", scope: null };
	}
}

/**
 * Same precedence as tower-core's ScopeFence: readonly, exclude, include. Inside the fence only CI configuration is
 * asked about, as it is when a command names it: it changes what runs later, outside this workspace.
 */
export function checkWrite(scope: Scope | null, workspace: string, absPath: string, autonomy: Autonomy): { verdict: WriteVerdict; rel: string } {
	const root = workspace.endsWith("/") ? workspace : `${workspace}/`;
	const normalized = normalize(absPath);
	if (!normalized.startsWith(root)) return { verdict: "outside_workspace", rel: absPath };
	const rel = normalized.slice(root.length);
	if (rel === ".git" || rel.startsWith(".git/")) return { verdict: "outside_workspace", rel };
	if (!scope) return { verdict: "unreadable", rel };
	if (isProtected(scope.readonly, rel)) return { verdict: "readonly", rel };
	if (isProtected(scope.exclude, rel)) return { verdict: "excluded", rel };
	if (scope.include.length > 0 && !scope.include.some((g) => globToRegExp(g).test(rel))) return { verdict: "outside_scope", rel };
	if (autonomy !== "autonomous" && CI_PATH_RE.test(rel)) return { verdict: "ci_config", rel };
	return { verdict: "allowed", rel };
}

/** Resolves `.` and `..` segments without touching the file system. */
export function normalize(p: string): string {
	const out: string[] = [];
	for (const seg of p.split("/")) {
		if (seg === "" || seg === ".") continue;
		if (seg === "..") out.pop();
		else out.push(seg);
	}
	return `/${out.join("/")}`;
}

/** Resolves symlinks segment-by-segment (including dangling links); fails closed on loops, ENOTDIR, or unreadable links. */
export function resolveThroughLinks(absPath: string, maxHops = 40, followFinalLink = true): string {
	const resolved: string[] = [];
	const stack = (absPath.startsWith("/") ? absPath : `${process.cwd()}/${absPath}`).split("/").reverse();
	let hops = 0;
	while (stack.length > 0) {
		const seg = stack.pop() as string;
		if (seg === "" || seg === ".") continue;
		if (seg === "..") { resolved.pop(); continue; }
		const candidate = `/${resolved.length ? `${resolved.join("/")}/${seg}` : seg}`;
		let st: ReturnType<typeof lstatSync>;
		try {
			st = lstatSync(candidate);
		} catch (e) {
			if ((e as NodeJS.ErrnoException).code === "ENOENT") { resolved.push(seg); continue; }
			throw e;
		}
		if (!st.isSymbolicLink()) {
			if (!st.isDirectory() && stack.length > 0) {
				throw Object.assign(new Error(`ENOTDIR: not a directory, lstat '${candidate}'`), { code: "ENOTDIR" });
			}
			resolved.push(seg);
			continue;
		}
		if (!followFinalLink && stack.length === 0) { resolved.push(seg); continue; }
		if (++hops > maxHops) throw Object.assign(new Error(`too many symbolic links while resolving ${absPath}`), { code: "ELOOP" });
		const target = readlinkSync(candidate);
		if (target.startsWith("/")) resolved.length = 0;
		for (const p of target.split("/").reverse()) stack.push(p);
	}
	return `/${resolved.join("/")}`;
}

export type BashVerdict = { action: "allow" } | { action: "ask"; reason: Text };

const REASON = {
	push: { zh: "推送到远端（单向门）", en: "push to a remote (one-way door)" },
	publish: { zh: "发布包（单向门）", en: "publish a package (one-way door)" },
	gh: { zh: "在 GitHub 上创建或合并（单向门）", en: "create or merge on GitHub (one-way door)" },
	resetHard: { zh: "丢弃工作区改动", en: "discard workspace changes" },
	gitClean: { zh: "删除未跟踪文件", en: "delete untracked files" },
	gitHistory: { zh: "改变分支或历史", en: "change branches or history" },
	sudo: { zh: "以管理员权限运行", en: "run as administrator" },
	rmRoot: { zh: "删除根目录或主目录", en: "delete the root or home directory" },
	pipeExec: { zh: "下载并执行脚本", en: "download and run a script" },
	addDep: { zh: "新增依赖", en: "add a dependency" },
	rmRecursive: { zh: "递归删除", en: "delete recursively" },
	gitDynamic: { zh: "git 子命令或别名在运行时才确定", en: "a git subcommand or alias only known when it runs" },
	unparsed: { zh: "无法可靠解析的命令", en: "a command Tower cannot parse reliably" },
	dynamic: { zh: "运行时才确定的命令", en: "a command only known when it runs" },
	cautious: { zh: "谨慎模式：运行非只读命令", en: "cautious mode: a command that is not read-only" },
	cautiousRedirect: { zh: "谨慎模式：命令包含文件写入重定向", en: "cautious mode: command writes via file redirection" },
	cautiousSub: { zh: "谨慎模式：命令包含子命令替换或内联脚本", en: "cautious mode: command uses substitution or an inline script" },
} satisfies Record<string, Text>;

const PUBLISH_TOOLS = new Set(["npm", "pnpm", "yarn", "cargo", "gem", "twine"]);
const DOWNLOADERS = new Set(["curl", "wget"]);
const SCRIPT_INTERPRETERS = new Set(["sh", "bash", "zsh", "dash", "ksh", "ash", "fish", "python", "python3", "node", "perl", "ruby"]);
const GIT_GLOBAL_VALUE_FLAGS = new Set(["-C", "-c", "--git-dir", "--work-tree", "--namespace", "--super-prefix", "--config-env"]);
/** Environment that points git at other configuration (and so other aliases). */
const GIT_CONFIG_ENV = /^(GIT_CONFIG.*|GIT_DIR|GIT_COMMON_DIR|HOME|XDG_CONFIG_HOME)$/i;
const EXPORTERS = new Set(["export", "declare", "typeset", "readonly", "local"]);
const CI_PATH_RE = /(?:^|\/)(?:\.github\/workflows(?:\/|$)|\.gitlab-ci(?:\.ya?ml)?$|ci\.ya?ml$)/i;

/** Extracts git's real subcommand & args after skipping global flags (`git -C dir push`). */
function gitSubcommand(args: string[]): { sub: string; rest: string[]; hasConfigFlag: boolean; setsAlias: boolean } {
	let i = 0;
	let hasConfigFlag = false;
	let setsAlias = false;
	while (i < args.length) {
		const a = args[i];
		if (a === "--") {
			i++;
			break;
		}
		if (a === "-c" || a.startsWith("-c") || a.startsWith("--config-env")) {
			hasConfigFlag = true;
			// `-c alias.p=push`, `-calias.p=push`, `--config-env=alias.p=VAR`.
			const setting = a === "-c" || a === "--config-env" ? (args[i + 1] ?? "") : a.replace(/^(-c|--config-env=?)/, "");
			if (/^(alias|include|includeif)\./i.test(setting)) setsAlias = true;
		}
		if (GIT_GLOBAL_VALUE_FLAGS.has(a)) {
			i += 2;
			continue;
		}
		if (a.startsWith("-")) {
			i++;
			continue;
		}
		return { sub: a, rest: args.slice(i + 1), hasConfigFlag, setsAlias };
	}
	return { sub: "", rest: [], hasConfigFlag, setsAlias };
}

function hasShortOrLongFlag(args: string[], shortChar: string, longFlags: string[]): boolean {
	for (const a of args) {
		if (a === "--") break;
		if (longFlags.includes(a)) return true;
		if (a.startsWith("-") && !a.startsWith("--") && a.slice(1).includes(shortChar)) return true;
	}
	return false;
}

function positionalArgs(args: string[]): string[] {
	const out: string[] = [];
	let afterDash = false;
	for (const a of args) {
		if (!afterDash && a === "--") {
			afterDash = true;
			continue;
		}
		if (!afterDash && a.startsWith("-")) continue;
		out.push(a);
	}
	return out;
}

function isRootOrHomeTarget(target: string): boolean {
	const t = target.trim();
	return (
		t === "/" ||
		t === "/*" ||
		t === "~" ||
		t === "~/" ||
		t === "~/*" ||
		t === "$HOME" ||
		t === "$HOME/" ||
		t === "${HOME}" ||
		t === "${HOME}/"
	);
}

/**
 * Checks a single command (and, if its command name had escaped whitespace
 * such as `git\ push`, its whitespace-split view too) against one-way doors.
 */
function checkOneWayCommand(cmd: SimpleCommand): Text | null {
	const candidates: Array<{ name: string; args: string[] }> = [{ name: cmd.name, args: cmd.args }];
	if (cmd.hasEscapedWhitespaceInName && /\s/.test(cmd.name)) {
		const split = cmd.name.trim().split(/\s+/);
		if (split.length > 0) candidates.push({ name: split[0], args: [...split.slice(1), ...cmd.args] });
	}
	for (const { name, args } of candidates) {
		if (name === "sudo" || name === "doas" || name === "su") return REASON.sudo;
		if (name === "git") {
			const { sub, rest, setsAlias } = gitSubcommand(args);
			// An alias set for this command, or a subcommand that is only a
			// variable or substitution here, could be anything (`push`).
			if (setsAlias || cmd.env.some((e) => GIT_CONFIG_ENV.test(e.name))) return REASON.gitDynamic;
			if (/[$`]/.test(sub)) return REASON.gitDynamic;
			if (sub === "push") return REASON.push;
			if (sub === "reset" && rest.includes("--hard")) return REASON.resetHard;
			if (sub === "clean" && hasShortOrLongFlag(rest, "f", ["--force"])) return REASON.gitClean;
			if (sub === "checkout" || sub === "switch" || sub === "rebase") return REASON.gitHistory;
			if (sub === "branch" && hasShortOrLongFlag(rest, "D", ["--delete"])) return REASON.gitHistory;
		}
		if (PUBLISH_TOOLS.has(name) && positionalArgs(args)[0] === "publish") return REASON.publish;
		if (name === "gh") {
			const pos = positionalArgs(args);
			if (
				(pos[0] === "pr" || pos[0] === "release" || pos[0] === "repo") &&
				(pos[1] === "create" || pos[1] === "merge" || pos[1] === "delete")
			) {
				return REASON.gh;
			}
		}
		if (name === "rm") {
			const recursive = hasShortOrLongFlag(args, "r", ["--recursive"]) || hasShortOrLongFlag(args, "R", []);
			if (recursive && positionalArgs(args).some(isRootOrHomeTarget)) return REASON.rmRoot;
		}
	}
	return null;
}

function checkOneWayPipeline(pipe: Pipeline): Text | null {
	let sawDownloader = false;
	for (const c of pipe.commands) {
		if (DOWNLOADERS.has(c.name)) sawDownloader = true;
		else if (sawDownloader && SCRIPT_INTERPRETERS.has(c.name)) return REASON.pipeExec;
	}
	return null;
}

function checkStandardCommand(cmd: SimpleCommand): Text | null {
	const { name, args } = cmd;
	const pos = positionalArgs(args);
	if ((name === "npm" && (pos[0] === "install" || pos[0] === "i" || pos[0] === "add") && pos.length >= 2) ||
		(name === "pnpm" && (pos[0] === "add" || pos[0] === "install" || pos[0] === "i") && pos.length >= 2) ||
		((name === "yarn" || name === "bun") && pos[0] === "add" && pos.length >= 2)) {
		return REASON.addDep;
	}
	if (
		(name === "cargo" && pos[0] === "add") ||
		((name === "pip" || name === "pip3") && pos[0] === "install") ||
		((name === "uv" || name === "poetry") && pos[0] === "add") ||
		(name === "go" && pos[0] === "get")
	) {
		return REASON.addDep;
	}
	if (args.some((a) => CI_PATH_RE.test(a)) || cmd.redirects.some((r) => CI_PATH_RE.test(r.target))) {
		return TEXT.ci_config;
	}
	if (name === "rm" && (hasShortOrLongFlag(args, "r", ["--recursive"]) || hasShortOrLongFlag(args, "R", []))) {
		return REASON.rmRecursive;
	}
	return null;
}

const PURE_READ_ONLY = new Set([
	"ls",
	"cat",
	"head",
	"tail",
	"wc",
	"grep",
	"egrep",
	"fgrep",
	"rg",
	"fd",
	"tree",
	"pwd",
	"echo",
	"printf",
	"which",
	"file",
	"stat",
	"diff",
	"true",
	"false",
	"test",
	"[",
	"basename",
	"dirname",
	"realpath",
]);

/** Wrappers that leave a read-only command read-only; others write files of their own or change what it reaches. */
const READ_ONLY_WRAPPERS = new Set(["env", "command", "builtin", "nohup", "time", "nice", "timeout"]);
const FIND_MUTATING = new Set(["-delete", "-exec", "-execdir", "-ok", "-okdir", "-fprint", "-fprintf", "-fls"]);
const GIT_READ_ONLY = new Set(["status", "diff", "log", "show", "blame", "grep", "ls-files", "rev-parse", "describe"]);
const PKG_MANAGERS = new Set(["npm", "pnpm", "yarn", "bun"]);
const PKG_SAFE_SCRIPTS = new Set(["test", "lint", "typecheck", "check", "build"]);

function isReadOnlyOrTestCommand(cmd: SimpleCommand): boolean {
	if (cmd.inlineScript || cmd.hasDynamicName) return false;
	if (cmd.wrappers.some((w) => !READ_ONLY_WRAPPERS.has(w))) return false;
	const { name, args } = cmd;
	if (PURE_READ_ONLY.has(name)) return true;
	if (name === "command") {
		return args.some((a) => a === "-v" || a === "-V");
	}
	if (name === "find") {
		return !args.some((a) => FIND_MUTATING.has(a));
	}
	if (name === "git") {
		const { sub, hasConfigFlag } = gitSubcommand(args);
		return !hasConfigFlag && GIT_READ_ONLY.has(sub);
	}
	if (PKG_MANAGERS.has(name)) {
		const pos = positionalArgs(args);
		if (pos[0] === "run") return PKG_SAFE_SCRIPTS.has(pos[1] ?? "");
		return PKG_SAFE_SCRIPTS.has(pos[0] ?? "");
	}
	if (name === "cargo") {
		const pos = positionalArgs(args);
		const sub = pos[0] ?? "";
		if (sub === "test" || sub === "check" || sub === "clippy" || sub === "build") return true;
		if (sub === "fmt") return args.includes("--check");
		return false;
	}
	if (name === "go") {
		const sub = positionalArgs(args)[0] ?? "";
		return sub === "test" || sub === "vet" || sub === "build";
	}
	if (name === "pytest" || name === "tsc") return true;
	if (name === "node") {
		return args.includes("--test") && !args.some((a) => a === "-e" || a === "--eval" || a === "-p" || a === "--print");
	}
	return false;
}

export function checkBash(command: string, autonomy: Autonomy): BashVerdict {
	const parsed = parseShell(command);
	// A wrapper's words naming a guarded program are checked as commands too.
	const all = [...parsed.commands, ...parsed.candidates];

	for (const pipe of parsed.pipelines) {
		const reason = checkOneWayPipeline(pipe);
		if (reason) return { action: "ask", reason };
	}
	for (const cmd of all) {
		const reason = checkOneWayCommand(cmd);
		if (reason) return { action: "ask", reason };
	}
	// Configuration git reads (and so its aliases) set for later commands:
	// `HOME=/x; git p`, `export GIT_CONFIG_GLOBAL=…`.
	const exported = parsed.commands
		.filter((c) => EXPORTERS.has(c.name))
		.flatMap((c) => c.args.map((a) => a.split("=")[0]));
	if (
		all.some((c) => c.name === "git") &&
		[...parsed.assignments, ...exported].some((n) => GIT_CONFIG_ENV.test(n))
	) {
		return { action: "ask", reason: REASON.gitDynamic };
	}
	// What the parser could not follow could hide a one-way door: ask in
	// every mode.
	if (parsed.parseError) return { action: "ask", reason: REASON.unparsed };
	// The same holds for a command only known when it runs: a name that is
	// not a literal word, `eval` of a non-literal, or `sh -c` of one.
	if (parsed.hasDynamicCommand) return { action: "ask", reason: REASON.dynamic };
	if (autonomy === "autonomous") return { action: "allow" };

	for (const cmd of all) {
		const reason = checkStandardCommand(cmd);
		if (reason) return { action: "ask", reason };
	}
	if (autonomy === "standard") return { action: "allow" };

	// Cautious preset: fail closed on write redirections, substitutions,
	// dynamic command names, inline scripts, or non-allowlisted commands.
	if (parsed.hasFileWriteRedirection) return { action: "ask", reason: REASON.cautiousRedirect };
	if (parsed.hasCommandSubstitution || parsed.hasProcessSubstitution || parsed.hasInlineScript || parsed.hasDynamicCommand) {
		return { action: "ask", reason: REASON.cautiousSub };
	}
	if (parsed.commands.length === 0) return { action: "ask", reason: REASON.cautious };
	if (parsed.commands.every(isReadOnlyOrTestCommand)) return { action: "allow" };
	return { action: "ask", reason: REASON.cautious };
}

/** Environment variables that look like credentials never reach the agent's shell. */
const SECRET_NAME = /(KEY|TOKEN|SECRET|PASSWORD|PASSWD|CREDENTIAL|AUTH|COOKIE|SESSION)/i;
const ALWAYS_KEEP = new Set(["PATH", "HOME", "USER", "LOGNAME", "SHELL", "LANG", "TERM", "TMPDIR", "PWD"]);

/** Proxy settings: without the network they only point at a way out. */
const PROXY_NAME = /^(https?|all|ftp|no)_proxy$/i;

export function scrubEnv(env: Record<string, string | undefined>, network = false): Record<string, string | undefined> {
	const out: Record<string, string | undefined> = {};
	for (const [k, v] of Object.entries(env)) {
		if (!network && PROXY_NAME.test(k)) continue;
		if (ALWAYS_KEEP.has(k) || !SECRET_NAME.test(k)) out[k] = v;
	}
	return out;
}

/** Whether `absPath` (symlinks already resolved) lies inside one of `roots`. */
export function checkRead(roots: string[], absPath: string): boolean {
	const p = normalize(absPath);
	return roots.some((r) => {
		const root = normalize(r);
		return p === root || p.startsWith(`${root}/`);
	});
}

/** POSIX single-quote escaping. */
export function shellQuote(s: string): string {
	return `'${s.replace(/'/g, `'\\''`)}'`;
}

/** Wraps a command so it runs under the macOS Seatbelt profile Tower wrote. */
export function sandboxed(command: string, profile: string): string {
	return `exec /usr/bin/sandbox-exec -f ${shellQuote(profile)} /bin/bash -c ${shellQuote(command)}`;
}

/**
 * Pi's bash has no timeout unless the model asks for one; a command that
 * hangs (a search of the whole disk, a server left in the foreground) would
 * hold the run until the stall alarm. Commands get five minutes unless the
 * model asks for another limit.
 */
export const DEFAULT_COMMAND_TIMEOUT_SECS = 300;

export function withDefaultTimeout<T>(params: T): T {
	const p = params as { timeout?: unknown };
	if (p && typeof p === "object" && p.timeout === undefined) {
		return { ...p, timeout: DEFAULT_COMMAND_TIMEOUT_SECS } as T;
	}
	return params;
}

/** The exact 7 tools Tower exposes through its MCP server (7-tool budget). */
export const TOWER_TOOLS = new Set(["read", "write", "edit", "bash", "ask_user", "log", "submit"]);

/** Known built-in tool names across Claude Code, Codex, Gemini CLI, and OpenCode. */
export const KNOWN_BUILTIN_TOOLS = new Set([
	"bash",
	"Bash",
	"read",
	"Read",
	"write",
	"Write",
	"edit",
	"Edit",
	"MultiEdit",
	"read_file",
	"write_file",
	"edit_file",
	"read_many_files",
	"replace",
	"apply_patch",
	"shell",
	"local_shell",
	"exec_command",
	"run_shell_command",
	"terminal",
	"web_fetch",
	"WebFetch",
	"webfetch",
	"web_search",
	"WebSearch",
	"google_web_search",
	"glob",
	"Glob",
	"grep",
	"Grep",
	"list_directory",
	"search_file_content",
	"LS",
	"NotebookEdit",
	"Task",
	"TodoWrite",
]);

export interface PermissionDecision {
	allowed: boolean;
	toolName: string;
	reason: string;
	outcome: { outcome: string; optionId?: unknown };
}

function nonEmptyStr(v: unknown): string | null {
	return typeof v === "string" && v.trim().length > 0 ? v.trim() : null;
}

/**
 * The arguments each of Tower's tools takes, by JSON type, and the ones it
 * requires: the schemas of `acp_tools.ts` (ACP_TOOLS), which a test keeps
 * the same.
 */
export const TOWER_TOOL_ARGS: Record<string, { required: string[]; types: Record<string, string> }> = {
	read: { required: ["path"], types: { path: "string", offset: "number", limit: "number" } },
	write: { required: ["path", "content"], types: { path: "string", content: "string" } },
	edit: { required: ["path", "edits"], types: { path: "string", edits: "array" } },
	bash: { required: ["command"], types: { command: "string", timeout: "number" } },
	ask_user: { required: ["question"], types: { question: "string", options: "array", why: "string" } },
	log: { required: ["kind", "text"], types: { kind: "string", text: "string" } },
	submit: {
		required: ["summary"],
		types: { outcome: "string", summary: "string", blocker_reason: "string", criteria: "array" },
	},
};

/** ACP tool kinds that fit each of Tower's tools; `other` and `think` fit any (they say nothing runs). */
const TOWER_TOOL_KINDS: Record<string, string[]> = {
	read: ["read", "search"],
	write: ["edit"],
	edit: ["edit"],
	bash: ["execute"],
};

/**
 * Tower's tool an adapter's tool name dispatches to: `mcp__<server>__<tool>`
 * (Claude Code, OpenCode), `<server>__<tool>` (Codex, Gemini CLI), or the bare
 * tool with the request's server said to be Tower's. A path (`tower/read`) or
 * a command name (`tower:bash`) is not a tool name: a shell would run it.
 */
function towerToolOf(name: string, serverName: string, explicitServer: string | null): string | null {
	for (const prefix of [`mcp__${serverName}__`, `${serverName}__`]) {
		if (name.startsWith(prefix)) {
			const tool = name.slice(prefix.length);
			return TOWER_TOOLS.has(tool) ? tool : null;
		}
	}
	return explicitServer === serverName && TOWER_TOOLS.has(name) ? name : null;
}

function isJsonType(v: unknown, type: string): boolean {
	switch (type) {
		case "string":
			return typeof v === "string";
		case "array":
			return Array.isArray(v);
		case "number":
			return typeof v === "number" || (typeof v === "string" && v.trim() !== "" && Number.isFinite(Number(v)));
		default:
			return true;
	}
}

/**
 * Whether `input` is an argument object of Tower's `tool`: every argument the
 * tool takes that is there has the tool's type (a command is a string, never
 * an engine shell's argv). Keys the tool does not take are left alone: with
 * the tool's name known, they cannot make anything else run.
 */
function isTowerArgs(tool: string, input: unknown): boolean {
	const spec = TOWER_TOOL_ARGS[tool];
	if (!spec || typeof input !== "object" || input === null || Array.isArray(input)) return false;
	const args = input as Record<string, unknown>;
	return Object.entries(spec.types).every(([k, type]) => !Object.hasOwn(args, k) || isJsonType(args[k], type));
}

/**
 * Engine Onboarding Trust Gate evaluator for ACP `session/request_permission`.
 *
 * Decides by what will run (F-035). The request must name one of Tower's
 * tools by the adapter's own tool name (Claude Code's `name` or
 * `_meta.claudeCode.toolName`, Codex, Gemini CLI, OpenCode and generic MCP
 * fields; with a server, it must be Tower's), and nothing in it may say
 * something else runs: its `kind`, when it has one, fits that tool, and its
 * `rawInput`, when it has one, is that tool's arguments. A title is never a
 * tool's name: it is what the adapter displays, which it may build from what
 * runs (a spec-only adapter titles a shell request with its command). Fails
 * closed: every built-in tool, unknown MCP server, lookalike or path-shaped
 * name and request without a tool name is rejected (or cancelled when no
 * reject option is offered).
 */
export function evaluatePermission(
	params: Record<string, unknown>,
	serverName = "tower",
): PermissionDecision {
	const options = (Array.isArray(params.options) ? params.options : []) as Array<Record<string, unknown>>;
	const call = (params.toolCall ?? {}) as Record<string, unknown>;
	const meta = (call._meta ?? {}) as Record<string, unknown>;

	const structuredNames = [
		nonEmptyStr((meta.claudeCode as Record<string, unknown> | undefined)?.toolName),
		nonEmptyStr((meta.codex as Record<string, unknown> | undefined)?.toolName),
		nonEmptyStr((meta.gemini as Record<string, unknown> | undefined)?.toolName),
		nonEmptyStr((meta.opencode as Record<string, unknown> | undefined)?.toolName),
		nonEmptyStr((meta.mcp as Record<string, unknown> | undefined)?.toolName),
		nonEmptyStr(call.toolName),
		nonEmptyStr(call.name),
		nonEmptyStr(call.tool),
	].filter((x): x is string => x !== null);

	const explicitServer =
		nonEmptyStr((meta.mcp as Record<string, unknown> | undefined)?.serverName) ??
		nonEmptyStr(meta.mcpServerName) ??
		nonEmptyStr(call.mcpServer) ??
		nonEmptyStr(call.serverName) ??
		nonEmptyStr(params.serverName);

	const title = nonEmptyStr(call.title);
	const displayName = structuredNames[0] ?? title ?? "<unnamed>";
	// Absent and null alike: nothing said about the arguments.
	const input = call.rawInput ?? null;

	const choose = (allowed: boolean, reason: string): PermissionDecision => {
		const kinds = allowed ? ["allow_once", "allow_always"] : ["reject_once", "reject_always"];
		const pick = kinds.map((k) => options.find((o) => o.kind === k)).find(Boolean);
		const outcome = pick ? { outcome: "selected", optionId: pick.optionId } : { outcome: "cancelled" };
		return { allowed, toolName: displayName, reason, outcome };
	};
	const notTowers = (name: string) =>
		KNOWN_BUILTIN_TOOLS.has(name)
			? choose(false, `built-in tool "${name}" is forbidden by Tower Trust Gate`)
			: choose(false, `tool "${name}" is not prefixed with mcp__${serverName}__`);

	// When explicit MCP server metadata is present, it MUST match Tower's server name.
	if (explicitServer !== null && explicitServer !== serverName) {
		return choose(false, `unauthorized MCP server "${explicitServer}"`);
	}

	if (structuredNames.length === 0) {
		if (title === null) return choose(false, "permission request omitted tool identity");
		const prefix = `mcp__${serverName}__`;
		const named = title.startsWith(prefix) && TOWER_TOOLS.has(title.slice(prefix.length));
		return named ? choose(false, `"${title}" is only a title: the request names no tool`) : notTowers(title);
	}
	// Every structured tool name field must name the same tool of Tower's.
	const tools = structuredNames.map((n) => towerToolOf(n, serverName, explicitServer));
	const stranger = tools.indexOf(null);
	if (stranger >= 0) return notTowers(structuredNames[stranger]);
	if (new Set(tools).size > 1) return choose(false, `tool names disagree (${structuredNames.join(", ")})`);
	const tool = tools[0] as string;

	// What will run: an engine's own shell, edit, delete, move or fetch is not Tower's tool.
	const kind = nonEmptyStr(call.kind);
	if (kind !== null && kind !== "other" && kind !== "think" && !(TOWER_TOOL_KINDS[tool] ?? []).includes(kind)) {
		return choose(false, `a "${kind}" request is not Tower's ${tool}`);
	}
	if (input !== null && !isTowerArgs(tool, input)) {
		return choose(false, `the request's arguments are not those of Tower's ${tool}`);
	}
	return choose(true, `verified Tower MCP tool "${displayName}"`);
}

/**
 * The ACP bridge's answer to a permission request: Tower's own tools
 * (`mcp__tower__*`) gate themselves and are allowed; anything else — a
 * tool the agent should not have — is refused; with no refusal to pick,
 * the request is cancelled.
 */
export function permissionOutcome(
	params: Record<string, unknown>,
	serverName = "tower",
): { outcome: string; optionId?: unknown } {
	return evaluatePermission(params, serverName).outcome;
}

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { MAX_FILE_BYTES, imageMime, sandboxedOperations } from "./sandboxfs.ts";

const HAS_SANDBOX_EXEC = existsSync("/usr/bin/sandbox-exec");

test("image types are recognised from magic bytes", () => {
	assert.equal(imageMime(Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])), "image/png");
	assert.equal(imageMime(Buffer.from([0xff, 0xd8, 0xff, 0xe0])), "image/jpeg");
	assert.equal(imageMime(Buffer.from("GIF89a")), "image/gif");
	assert.equal(imageMime(Buffer.from("RIFF\x00\x00\x00\x00WEBP", "latin1")), "image/webp");
	assert.equal(imageMime(Buffer.from("hello world")), null);
});

test("file operations obey the sandbox profile", { skip: !HAS_SANDBOX_EXEC }, async () => {
	const root = realpathSync(mkdtempSync(join(tmpdir(), "tower-fs-")));
	const ws = join(root, "ws");
	const secret = join(root, "secret");
	const sshDir = join(root, "fake-home", ".ssh");
	mkdirSync(ws);
	mkdirSync(secret);
	mkdirSync(sshDir, { recursive: true });
	writeFileSync(join(ws, "a.txt"), "inside");
	writeFileSync(join(ws, "pic.png"), Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0]));
	writeFileSync(join(secret, "key"), "SECRET");
	writeFileSync(join(sshDir, "id_ed25519"), "PRIVATE KEY");
	const realSsh = join(realpathSync(homedir()), ".ssh");
	const profile = join(root, "p.sb");
	writeFileSync(
		profile,
		`(version 1)(allow default)
(deny file-read* (subpath "${secret}") (subpath "${sshDir}") (subpath "${realSsh}"))
(deny file-write* (subpath "${root}"))
(allow file-write* (subpath "${ws}"))`,
	);
	const ops = sandboxedOperations(profile);
	try {
		assert.equal(ops.helperPid(), null, "helper spawns lazily on first use");
		assert.equal((await ops.read.readFile(join(ws, "a.txt"))).toString(), "inside");
		const pid1 = ops.helperPid();
		assert.ok(pid1 !== null && pid1 > 0, "persistent helper stays alive after first call");

		await ops.read.access(join(ws, "a.txt"));
		assert.equal(ops.helperPid(), pid1, "subsequent calls reuse the same persistent helper");
		assert.equal(await ops.read.detectImageMimeType?.(join(ws, "pic.png")), "image/png");
		assert.equal(await ops.read.detectImageMimeType?.(join(ws, "a.txt")), null);

		await assert.rejects(ops.read.readFile(join(secret, "key")), /not permitted by Tower's sandbox/);
		await assert.rejects(ops.read.readFile(join(sshDir, "id_ed25519")), /not permitted by Tower's sandbox/);
		if (existsSync(realSsh)) {
			await assert.rejects(ops.read.access(realSsh), /not permitted/);
		}
		await assert.rejects(ops.read.access(join(secret, "key")), /not permitted/);
		await assert.rejects(ops.read.access(join(ws, "missing")), /No such file/);

		await ops.write.mkdir(join(ws, "d/e"));
		await ops.write.writeFile(join(ws, "d/e/b.txt"), "written 'quoted' $HOME\n");
		assert.equal(readFileSync(join(ws, "d/e/b.txt"), "utf8"), "written 'quoted' $HOME\n");
		await assert.rejects(ops.write.writeFile(join(root, "escape.txt"), "x"), /not permitted/);
		assert.ok(!existsSync(join(root, "escape.txt")));
	} finally {
		ops.close();
		assert.equal(ops.helperPid(), null, "close() stops the persistent helper");
	}
});

test("persistent helper enforces 16 MiB cap, auto-restarts on crash, and runs fast", { skip: !HAS_SANDBOX_EXEC }, async () => {
	const root = realpathSync(mkdtempSync(join(tmpdir(), "tower-fs-perf-")));
	const ws = join(root, "ws");
	mkdirSync(ws);
	const f = join(ws, "hello.txt");
	writeFileSync(f, "fast-check");
	const big = join(ws, "big.bin");
	writeFileSync(big, Buffer.alloc(1024 * 1024 + 16, 0x61));
	const profile = join(root, "p.sb");
	writeFileSync(profile, `(version 1)(allow default)\n(deny file-write* (subpath "${root}"))\n(allow file-write* (subpath "${ws}"))`);

	// Verify file cap enforcement (using 1 MiB override for fast test, plus verifying default is 16 MiB).
	assert.equal(MAX_FILE_BYTES, 16 * 1024 * 1024);
	const capped = sandboxedOperations(profile, { maxFileBytes: 1024 * 1024 });
	try {
		await assert.rejects(capped.read.readFile(big), /exceeds .* byte limit/);
		await assert.rejects(capped.write.writeFile(join(ws, "too-big.txt"), "x".repeat(1024 * 1024 + 1)), /exceeds .* byte limit/);
		assert.ok(!existsSync(join(ws, "too-big.txt")));
	} finally {
		capped.close();
	}

	// Verify single persistent helper speed + auto-restart after SIGKILL crash.
	const ops = sandboxedOperations(profile);
	try {
		// Warm up helper spawn once.
		assert.equal((await ops.read.readFile(f)).toString(), "fast-check");
		const pidBefore = ops.helperPid();
		assert.ok(pidBefore !== null);

		const N = 50;
		const t0 = performance.now();
		for (let i = 0; i < N; i++) {
			const buf = await ops.read.readFile(f);
			assert.equal(buf.toString(), "fast-check");
		}
		const elapsedMs = performance.now() - t0;
		const perCallMs = elapsedMs / N;
		assert.equal(ops.helperPid(), pidBefore, "all 50 reads served by one persistent helper");
		// Per-call sandbox-exec spawns cost ~15ms/call (~750ms+ for 50 calls); persistent helper is < 5ms/call.
		assert.ok(perCallMs < 8, `expected persistent helper < 8 ms/call, got ${perCallMs.toFixed(2)} ms/call (${elapsedMs.toFixed(1)} ms total)`);

		// Kill helper and prove transparent auto-restart.
		process.kill(pidBefore, "SIGKILL");
		await new Promise((r) => setTimeout(r, 100));
		assert.equal((await ops.read.readFile(f)).toString(), "fast-check");
		const pidAfter = ops.helperPid();
		assert.ok(pidAfter !== null && pidAfter !== pidBefore, "helper auto-restarted with a new PID");
	} finally {
		ops.close();
	}
});

test("falls back cleanly to per-call sandbox-exec when persistent helper is unavailable", { skip: !HAS_SANDBOX_EXEC }, async () => {
	const root = realpathSync(mkdtempSync(join(tmpdir(), "tower-fs-fb-")));
	const ws = join(root, "ws");
	const secret = join(root, "secret");
	mkdirSync(ws);
	mkdirSync(secret);
	writeFileSync(join(ws, "ok.txt"), "fallback-ok");
	writeFileSync(join(secret, "s"), "nope");
	const profile = join(root, "p.sb");
	writeFileSync(
		profile,
		`(version 1)(allow default)\n(deny file-read* (subpath "${secret}"))\n(deny file-write* (subpath "${root}"))\n(allow file-write* (subpath "${ws}"))`,
	);

	const ops = sandboxedOperations(profile, {
		helperCommand: "/nonexistent/tower-fs-helper",
		disableNodeHelper: true,
	});
	try {
		assert.equal((await ops.read.readFile(join(ws, "ok.txt"))).toString(), "fallback-ok");
		assert.equal(ops.helperPid(), null, "uses per-call fallback when helper binary is missing");
		await assert.rejects(ops.read.readFile(join(secret, "s")), /not permitted by Tower's sandbox/);
		await assert.rejects(ops.write.writeFile(join(root, "bad.txt"), "x"), /not permitted/);
	} finally {
		ops.close();
	}
});

test("a FIFO or a helper that never answers cannot hang file operations", { skip: !HAS_SANDBOX_EXEC }, async () => {
	const root = realpathSync(mkdtempSync(join(tmpdir(), "tower-fs-fifo-")));
	const ws = join(root, "ws");
	mkdirSync(ws);
	writeFileSync(join(ws, "ok.txt"), "still-ok");
	const fifo = join(ws, "pipe");
	execFileSync("/usr/bin/mkfifo", [fifo]);
	const profile = join(root, "p.sb");
	writeFileSync(profile, `(version 1)(allow default)\n(deny file-write* (subpath "${root}"))\n(allow file-write* (subpath "${ws}"))`);
	const within = <T>(p: Promise<T>, ms: number): Promise<T> =>
		Promise.race([p, new Promise<T>((_, rej) => setTimeout(() => rej(new Error(`still waiting after ${ms} ms`)), ms).unref())]);

	// What the agent made in its workspace is not a file to read.
	const ops = sandboxedOperations(profile);
	try {
		await assert.rejects(within(ops.read.readFile(fifo), 5000), /not a regular file/);
		await assert.rejects(within(ops.read.access(fifo), 5000), /not a regular file/);
		assert.equal(await within(ops.read.detectImageMimeType?.(fifo) ?? Promise.resolve(null), 5000), null);
		assert.equal((await ops.read.readFile(join(ws, "ok.txt"))).toString(), "still-ok");
	} finally {
		ops.close();
	}

	// A helper that stops answering fails the request and is replaced.
	const silent = [
		process.execPath,
		"-e",
		`require("node:readline").createInterface({ input: process.stdin }).on("line", (l) => { const r = JSON.parse(l); if (r.op === "ping") process.stdout.write(JSON.stringify({ id: r.id, ok: true }) + "\\n"); });`,
	];
	const stuck = sandboxedOperations(profile, { helperCommand: silent, disableNodeHelper: true, requestTimeoutMs: 300 });
	try {
		await assert.rejects(within(stuck.read.readFile(join(ws, "ok.txt")), 5000), /timed out/);
		assert.equal(stuck.helperPid(), null, "a helper that timed out is stopped, not reused");
		// The next request starts a new helper (which, being the same, times out too).
		await assert.rejects(within(stuck.read.readFile(join(ws, "ok.txt")), 5000), /timed out/);
	} finally {
		stuck.close();
	}
});

/**
 * F-033 (review round 1): the parent writes each request as JSON, which leaves U+2028 and U+2029 unescaped. The inline
 * helper read its requests with Node's readline, which ends a line there too: a request whose path held one was cut
 * in two, never answered, and the call timed out. Every request must arrive whole.
 */
test("the inline helper takes a path holding U+2028 or U+2029 whole", { skip: !HAS_SANDBOX_EXEC }, async () => {
	const root = realpathSync(mkdtempSync(join(tmpdir(), "tower-fs-u2028-")));
	const ws = join(root, "ws");
	mkdirSync(ws);
	const file = join(ws, "a b c.txt");
	writeFileSync(file, "inside");
	const profile = join(root, "p.sb");
	writeFileSync(profile, `(version 1)(allow default)\n(deny file-write* (subpath "${root}"))\n(allow file-write* (subpath "${ws}"))`);
	const configured = process.env.TOWER_FS_HELPER;
	delete process.env.TOWER_FS_HELPER;
	const ops = sandboxedOperations(profile, { requestTimeoutMs: 3000 });
	try {
		assert.equal((await ops.read.readFile(file)).toString(), "inside");
		assert.ok(ops.helperPid() !== null, "answered by the persistent helper, not the per-call fallback");
		await ops.read.access(file);
		const dir = join(ws, "d e");
		await ops.write.mkdir(dir);
		await ops.write.writeFile(join(dir, "x y.txt"), "written here");
		assert.equal(readFileSync(join(dir, "x y.txt"), "utf8"), "written here");
	} finally {
		ops.close();
		if (configured !== undefined) process.env.TOWER_FS_HELPER = configured;
	}
});

test("inline helper writeAtomic refuses dangling symlinks, live symlinks, and FIFOs while preserving atomic regular writes", async () => {
	const root = realpathSync(mkdtempSync(join(tmpdir(), "tower-fs-symlink-")));
	const ws = join(root, "ws");
	mkdirSync(ws);
	const shim = join(root, "passthrough-sandbox.sh");
	writeFileSync(shim, '#!/bin/sh\nshift 2\nexec "$@"\n');
	chmodSync(shim, 0o755);

	const configured = process.env.TOWER_FS_HELPER;
	delete process.env.TOWER_FS_HELPER;
	const ops = sandboxedOperations(join(root, "unused.sb"), { sandboxBin: shim, requestTimeoutMs: 5000 });
	try {
		// Regular file write succeeds atomically with no leftover temp files.
		const regular = join(ws, "regular.txt");
		await ops.write.writeFile(regular, "first");
		assert.equal(readFileSync(regular, "utf8"), "first");
		await ops.write.writeFile(regular, "second");
		assert.equal(readFileSync(regular, "utf8"), "second");
		assert.ok(!readdirSync(ws).some((n) => n.startsWith(".tower-fs-tmp-")));

		// Dangling symlink is refused and does not create the target.
		const danglingTarget = join(root, "dangling-canary.txt");
		const danglingLink = join(ws, "dangling-link");
		symlinkSync(danglingTarget, danglingLink);
		await assert.rejects(ops.write.writeFile(danglingLink, "nope"), /symbolic link/);
		assert.equal(existsSync(danglingTarget), false);

		// Live symlink to a regular file is refused and does not modify the target.
		const liveTarget = join(root, "live-target.txt");
		writeFileSync(liveTarget, "original");
		const liveLink = join(ws, "live-link");
		symlinkSync(liveTarget, liveLink);
		await assert.rejects(ops.write.writeFile(liveLink, "mutated"), /symbolic link/);
		assert.equal(readFileSync(liveTarget, "utf8"), "original");

		// FIFO write is refused without blocking.
		const fifo = join(ws, "write-pipe");
		execFileSync("mkfifo", [fifo]);
		await assert.rejects(ops.write.writeFile(fifo, "blocked"), /not a regular file/);

		// Traversal through an existing regular file fails without mutating existing files.
		const blocker = join(ws, "blocker");
		const victim = join(ws, "victim.txt");
		writeFileSync(blocker, "blocker-data");
		writeFileSync(victim, "victim-original");
		symlinkSync("blocker/../victim.txt", join(ws, "invalid-link"));
		await assert.rejects(ops.write.writeFile(join(blocker, "child.txt"), "nope"), /ENOTDIR|not a directory/i);
		await assert.rejects(ops.write.writeFile(`${blocker}/../victim.txt`, "nope"), /ENOTDIR|not a directory/i);
		await assert.rejects(ops.write.writeFile(join(ws, "invalid-link"), "nope"), /symbolic link/i);
		assert.equal(readFileSync(blocker, "utf8"), "blocker-data");
		assert.equal(readFileSync(victim, "utf8"), "victim-original");

		// Genuinely missing final file under a real directory succeeds.
		const missingFinal = join(ws, "missing-final.txt");
		await ops.write.writeFile(missingFinal, "fresh");
		assert.equal(readFileSync(missingFinal, "utf8"), "fresh");
	} finally {
		ops.close();
		if (configured !== undefined) process.env.TOWER_FS_HELPER = configured;
		rmSync(root, { recursive: true, force: true });
	}
});

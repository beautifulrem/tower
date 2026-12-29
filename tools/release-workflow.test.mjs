import test from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import { execFileSync, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

function loadWorkflow(name) {
  const filePath = path.join(repoRoot, '.github/workflows', name);
  const json = execFileSync(
    'ruby',
    ['-ryaml', '-rjson', '-e', 'puts JSON.generate(YAML.safe_load(File.read(ARGV[0])))', filePath],
    { encoding: 'utf8' },
  );
  return JSON.parse(json);
}

function getStep(workflow, jobName, stepName) {
  const job = workflow.jobs[jobName];
  assert.ok(job, `Missing job ${jobName}`);
  const step = job.steps.find((s) => s.name === stepName);
  assert.ok(step, `Missing step "${stepName}" in job ${jobName}`);
  return step;
}

function writeManifests(dir, { cargo, tauri, pkg }) {
  fs.mkdirSync(path.join(dir, 'apps/desktop/src-tauri'), { recursive: true });
  fs.writeFileSync(
    path.join(dir, 'Cargo.toml'),
    `[workspace]\nmembers = []\n\n[workspace.package]\nversion = "${cargo}"\n`,
  );
  fs.writeFileSync(
    path.join(dir, 'apps/desktop/src-tauri/tauri.conf.json'),
    JSON.stringify({ productName: 'Tower', version: tauri }, null, 2) + '\n',
  );
  fs.writeFileSync(
    path.join(dir, 'apps/desktop/package.json'),
    JSON.stringify({ name: '@tower/desktop', version: pkg }, null, 2) + '\n',
  );
}

function buildInfoPlist(version) {
  return `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key>
  <string>Tower</string>
  <key>CFBundleShortVersionString</key>
  <string>${version}</string>
</dict>
</plist>
`;
}

function createTarFromDir(sourceDir, tarPath, entryName) {
  execFileSync('tar', ['-C', sourceDir, '-cf', tarPath, entryName]);
}

test('workflow permission split, syntax, and signer invariants hold', () => {
  for (const file of ['ci.yml', 'adversarial.yml', 'release.yml', 'nightly.yml']) {
    const wf = loadWorkflow(file);
    assert.deepEqual(wf.permissions, {}, `${file} must have top-level permissions: {}`);
  }

  const release = loadWorkflow('release.yml');
  assert.deepEqual(release.jobs.preflight.permissions, { contents: 'read' });
  assert.deepEqual(release.jobs.build.permissions, { contents: 'read' });
  assert.deepEqual(release.jobs['sign-and-package'].permissions, {});
  assert.deepEqual(release.jobs.publish.permissions, { contents: 'write' });
  assert.deepEqual(release.jobs['homebrew-cask'].permissions, { contents: 'read' });

  assert.equal(release.jobs.build.needs, 'preflight');
  assert.deepEqual(release.jobs['sign-and-package'].needs, ['preflight', 'build']);
  assert.deepEqual(release.jobs.publish.needs, ['preflight', 'build', 'sign-and-package']);

  const buildJson = JSON.stringify(release.jobs.build);
  for (const secret of ['APPLE_CERTIFICATE', 'APPLE_SIGNING_IDENTITY', 'TAURI_SIGNING_PRIVATE_KEY']) {
    assert.ok(!buildJson.includes(secret), `build job must not reference ${secret}`);
  }

  for (const jobName of ['sign-and-package', 'publish']) {
    const hasCheckout = release.jobs[jobName].steps.some((s) => (s.uses || '').startsWith('actions/checkout'));
    assert.equal(hasCheckout, false, `${jobName} must not check out repository code`);
  }

  const updaterStep = getStep(release, 'sign-and-package', 'Sign updater archive and generate latest.json');
  assert.equal(
    updaterStep.env?.TOWER_UPDATER_PUBKEY,
    '${{ secrets.TOWER_UPDATER_PUBKEY }}',
    'updater signing step must receive TOWER_UPDATER_PUBKEY',
  );
  assert.match(
    updaterStep.run,
    /@tauri-apps\/cli@2\.12\.6 signer sign --app-version "\$VERSION" "\$dist_dir\/Tower\.app\.tar\.gz"/,
    'manual signer must pass --app-version "$VERSION"',
  );

  const publishStep = getStep(release, 'publish', 'Create draft GitHub release');
  assert.doesNotMatch(
    publishStep.run,
    /^\s*gh release delete\b/m,
    'publish job must never execute gh release delete',
  );

  for (const step of release.jobs['homebrew-cask'].steps) {
    if (step.run) {
      assert.ok(!step.run.includes('${{'), 'homebrew-cask run blocks must not interpolate ${{ }}');
      assert.doesNotMatch(step.run, /\bsed\b/, 'homebrew-cask must not use sed to edit cask');
    }
  }

  // Bash syntax check every run block across modified workflows
  for (const file of ['ci.yml', 'adversarial.yml', 'release.yml']) {
    const wf = loadWorkflow(file);
    for (const [jobName, job] of Object.entries(wf.jobs)) {
      for (const step of job.steps || []) {
        if (!step.run) continue;
        const res = spawnSync('bash', ['-n'], { input: step.run, encoding: 'utf8' });
        assert.equal(res.status, 0, `bash -n failed for ${file} ${jobName}/${step.name}: ${res.stderr}`);
      }
    }
  }
});

test('preflight accepts matching tag and manifests and stops on any mismatch', () => {
  const release = loadWorkflow('release.yml');
  const preflightStep = getStep(release, 'preflight', 'Validate tag and manifest versions');

  const runPreflight = (tag, versions) => {
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'tower-preflight-'));
    try {
      writeManifests(tmp, versions);
      const ghOutput = path.join(tmp, 'github_output');
      fs.writeFileSync(ghOutput, '');
      const res = spawnSync('bash', ['-e', '-c', preflightStep.run], {
        cwd: tmp,
        env: { ...process.env, GITHUB_REF_NAME: tag, GITHUB_OUTPUT: ghOutput },
        encoding: 'utf8',
      });
      return { status: res.status, stdout: res.stdout, stderr: res.stderr, output: fs.readFileSync(ghOutput, 'utf8') };
    } finally {
      fs.rmSync(tmp, { recursive: true, force: true });
    }
  };

  // Matching stable & prerelease tags succeed
  const okStable = runPreflight('v0.1.0', { cargo: '0.1.0', tauri: '0.1.0', pkg: '0.1.0' });
  assert.equal(okStable.status, 0, okStable.stderr);
  assert.match(okStable.output, /^version=0\.1\.0$/m);

  const okPre = runPreflight('v0.2.0-rc.1', { cargo: '0.2.0-rc.1', tauri: '0.2.0-rc.1', pkg: '0.2.0-rc.1' });
  assert.equal(okPre.status, 0, okPre.stderr);
  assert.match(okPre.output, /^version=0\.2\.0-rc\.1$/m);

  // Forgotten manifest bump: valid tag v0.2.0 against 0.1.0 manifests fails before build/signing
  const tagMismatch = runPreflight('v0.2.0', { cargo: '0.1.0', tauri: '0.1.0', pkg: '0.1.0' });
  assert.notEqual(tagMismatch.status, 0);
  assert.match(tagMismatch.stderr, /Version mismatch for tag v0\.2\.0/);

  // Single-manifest mismatches fail
  for (const [label, versions] of [
    ['Cargo.toml', { cargo: '0.1.1', tauri: '0.1.0', pkg: '0.1.0' }],
    ['tauri.conf.json', { cargo: '0.1.0', tauri: '0.1.1', pkg: '0.1.0' }],
    ['package.json', { cargo: '0.1.0', tauri: '0.1.0', pkg: '0.1.1' }],
  ]) {
    const res = runPreflight('v0.1.0', versions);
    assert.notEqual(res.status, 0, `expected failure when ${label} disagrees`);
    assert.match(res.stderr, /Version mismatch/);
  }

  // Malformed / injection tags fail
  for (const badTag of ['1.0.0', 'v1.0', 'v1.0.0$(id)', 'v1.0.0;id', 'v1.0.0\n$(id)']) {
    const res = runPreflight(badTag, { cargo: '1.0.0', tauri: '1.0.0', pkg: '1.0.0' });
    assert.notEqual(res.status, 0, `expected failure for malformed tag ${JSON.stringify(badTag)}`);
  }
});

test('sign-and-package stops before signing when extracted Tower.app Info.plist version mismatches', () => {
  const release = loadWorkflow('release.yml');
  const extractStep = getStep(release, 'sign-and-package', 'Validate and extract Tower.app');

  const runExtract = ({ expectedVersion, plistVersion, extraEntries = [] }) => {
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'tower-extract-'));
    try {
      const stage = path.join(tmp, 'stage');
      const runnerTemp = path.join(tmp, 'runner-temp');
      fs.mkdirSync(path.join(stage, 'Tower.app/Contents/MacOS'), { recursive: true });
      fs.mkdirSync(path.join(tmp, 'unsigned'), { recursive: true });
      fs.mkdirSync(runnerTemp, { recursive: true });
      fs.writeFileSync(path.join(stage, 'Tower.app/Contents/MacOS/Tower'), 'binary');
      if (plistVersion !== null) {
        fs.writeFileSync(path.join(stage, 'Tower.app/Contents/Info.plist'), buildInfoPlist(plistVersion));
      }
      for (const rel of extraEntries) {
        const dest = path.join(stage, rel);
        fs.mkdirSync(path.dirname(dest), { recursive: true });
        fs.writeFileSync(dest, 'injected');
      }
      const tarEntries = ['Tower.app', ...extraEntries.map((e) => e.split('/')[0])];
      execFileSync('tar', ['-C', stage, '-cf', path.join(tmp, 'unsigned/Tower.app.tar'), ...new Set(tarEntries)]);

      return spawnSync('bash', ['-e', '-c', extractStep.run], {
        cwd: tmp,
        env: { ...process.env, RUNNER_TEMP: runnerTemp, VERSION: expectedVersion },
        encoding: 'utf8',
      });
    } finally {
      fs.rmSync(tmp, { recursive: true, force: true });
    }
  };

  // Matching Info.plist succeeds
  const ok = runExtract({ expectedVersion: '0.2.0', plistVersion: '0.2.0' });
  assert.equal(ok.status, 0, ok.stderr);

  // Mismatched Info.plist stops before signing
  const mismatch = runExtract({ expectedVersion: '0.2.0', plistVersion: '0.1.0' });
  assert.notEqual(mismatch.status, 0);
  assert.match(mismatch.stderr, /aborting before signing/);

  // Missing Info.plist stops before signing
  const missingPlist = runExtract({ expectedVersion: '0.2.0', plistVersion: null });
  assert.notEqual(missingPlist.status, 0);
  assert.match(missingPlist.stderr, /Missing Info\.plist/);

  // Injected node_modules outside Tower.app is rejected
  const injected = runExtract({
    expectedVersion: '0.2.0',
    plistVersion: '0.2.0',
    extraEntries: ['node_modules/@tauri-apps/cli/index.js'],
  });
  assert.notEqual(injected.status, 0);
  assert.match(injected.stderr, /Archive entry outside Tower\.app/);
});

test('publish preserves existing drafts and stops with an actionable message', () => {
  const release = loadWorkflow('release.yml');
  const publishStep = getStep(release, 'publish', 'Create draft GitHub release');

  const runPublish = ({ ghViewMode, signed = 'true', notarized = 'true' }) => {
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'tower-publish-'));
    try {
      const binDir = path.join(tmp, 'bin');
      const logFile = path.join(tmp, 'gh.log');
      fs.mkdirSync(binDir, { recursive: true });
      fs.mkdirSync(path.join(tmp, 'dist'), { recursive: true });
      fs.mkdirSync(path.join(tmp, 'notes'), { recursive: true });
      fs.writeFileSync(path.join(tmp, 'dist/Tower_0.1.0_universal.dmg'), 'dmg');
      fs.writeFileSync(path.join(tmp, 'notes/notes.md'), 'Release notes\n');

      const ghStub = `#!/usr/bin/env bash
echo "$@" >> "${logFile}"
if [ "$1" = "release" ] && [ "$2" = "view" ]; then
  case "$GH_VIEW_MODE" in
    draft)
      echo '{"isDraft":true,"url":"https://github.com/beautifulrem/tower/releases/tag/untagged-123"}'
      exit 0
      ;;
    published)
      echo '{"isDraft":false,"url":"https://github.com/beautifulrem/tower/releases/tag/v0.1.0"}'
      exit 0
      ;;
    not_found)
      echo "release not found" >&2
      exit 1
      ;;
    api_error)
      echo "HTTP 500: Internal Server Error" >&2
      exit 1
      ;;
  esac
fi
if [ "$1" = "release" ] && [ "$2" = "create" ]; then
  exit 0
fi
echo "unexpected gh call: $*" >&2
exit 99
`;
      const ghPath = path.join(binDir, 'gh');
      fs.writeFileSync(ghPath, ghStub, { mode: 0o755 });

      const res = spawnSync('bash', ['-e', '-c', publishStep.run], {
        cwd: tmp,
        env: {
          ...process.env,
          PATH: `${binDir}:${process.env.PATH}`,
          GH_VIEW_MODE: ghViewMode,
          GH_TOKEN: 'stub',
          GH_REPO: 'beautifulrem/tower',
          GITHUB_SHA: 'deadbeefdeadbeefdeadbeefdeadbeefdeadbeef',
          VERSION: '0.1.0',
          SIGNED: signed,
          NOTARIZED: notarized,
        },
        encoding: 'utf8',
      });
      const calls = fs.existsSync(logFile) ? fs.readFileSync(logFile, 'utf8') : '';
      const notes = fs.readFileSync(path.join(tmp, 'notes/notes.md'), 'utf8');
      return { status: res.status, stdout: res.stdout, stderr: res.stderr, calls, notes };
    } finally {
      fs.rmSync(tmp, { recursive: true, force: true });
    }
  };

  // Existing draft must NOT be deleted or overwritten
  const draft = runPublish({ ghViewMode: 'draft' });
  assert.notEqual(draft.status, 0);
  assert.match(draft.stderr, /Draft release for v0\.1\.0 already exists/);
  assert.match(draft.stderr, /gh release delete v0\.1\.0/);
  assert.doesNotMatch(draft.calls, /release delete/);
  assert.doesNotMatch(draft.calls, /release create/);

  // Existing published release must NOT be deleted or overwritten
  const published = runPublish({ ghViewMode: 'published' });
  assert.notEqual(published.status, 0);
  assert.match(published.stderr, /Published release for v0\.1\.0 already exists/);
  assert.doesNotMatch(published.calls, /release delete/);
  assert.doesNotMatch(published.calls, /release create/);

  // API errors from gh release view must fail without creating/deleting
  const apiErr = runPublish({ ghViewMode: 'api_error' });
  assert.notEqual(apiErr.status, 0);
  assert.match(apiErr.stderr, /Failed to query existing release/);
  assert.doesNotMatch(apiErr.calls, /release create/);

  // Missing release creates draft pinned to GITHUB_SHA with proper signing notice
  const createdUnsigned = runPublish({ ghViewMode: 'not_found', signed: 'false', notarized: 'false' });
  assert.equal(createdUnsigned.status, 0, createdUnsigned.stderr);
  assert.match(createdUnsigned.calls, /release create v0\.1\.0 --draft --target deadbeef/);
  assert.match(createdUnsigned.notes, /not signed or notarized/);

  const createdUnnotarized = runPublish({ ghViewMode: 'not_found', signed: 'true', notarized: 'false' });
  assert.equal(createdUnnotarized.status, 0, createdUnnotarized.stderr);
  assert.match(createdUnnotarized.notes, /code-signed but not notarized/);

  const createdSigned = runPublish({ ghViewMode: 'not_found', signed: 'true', notarized: 'true' });
  assert.equal(createdSigned.status, 0, createdSigned.stderr);
  assert.doesNotMatch(createdSigned.notes, /Open Anyway/);
});

test('homebrew-cask publication gate and injection-safe cask update enforce signing and checksums', () => {
  const release = loadWorkflow('release.yml');
  const gateStep = getStep(release, 'homebrew-cask', 'Check release eligibility, signing evidence, and tap token');
  const bumpStep = getStep(release, 'homebrew-cask', 'Bump Casks/tower.rb');
  const validSha = 'a'.repeat(64);

  const runGate = ({ tag = 'v0.1.0', evidence = null, token = 'tok' }) => {
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'tower-gate-'));
    try {
      const binDir = path.join(tmp, 'bin');
      const ghOutput = path.join(tmp, 'github_output');
      fs.mkdirSync(binDir, { recursive: true });
      fs.writeFileSync(ghOutput, '');
      const evidencePath = path.join(tmp, 'fixture-evidence.json');
      if (evidence !== null) {
        fs.writeFileSync(evidencePath, JSON.stringify(evidence));
      }
      const ghStub = `#!/usr/bin/env bash
if [ "$1" = "release" ] && [ "$2" = "view" ]; then
  if [ -f "${evidencePath}" ]; then
    echo "Tower_0.1.0_universal.dmg"
    echo "SIGNING_EVIDENCE.json"
  else
    echo "Tower_0.1.0_universal.dmg"
  fi
  exit 0
fi
if [ "$1" = "release" ] && [ "$2" = "download" ]; then
  cp "${evidencePath}" SIGNING_EVIDENCE.json
  exit 0
fi
exit 99
`;
      fs.writeFileSync(path.join(binDir, 'gh'), ghStub, { mode: 0o755 });
      const res = spawnSync('bash', ['-e', '-c', gateStep.run], {
        cwd: tmp,
        env: {
          ...process.env,
          PATH: `${binDir}:${process.env.PATH}`,
          TAG: tag,
          GH_TOKEN: 'stub',
          GH_REPO: 'beautifulrem/tower',
          HOMEBREW_TAP_TOKEN: token,
          GITHUB_OUTPUT: ghOutput,
        },
        encoding: 'utf8',
      });
      return { status: res.status, stderr: res.stderr, output: fs.readFileSync(ghOutput, 'utf8') };
    } finally {
      fs.rmSync(tmp, { recursive: true, force: true });
    }
  };

  // Missing SIGNING_EVIDENCE.json skips cleanly
  const noEvidence = runGate({ evidence: null });
  assert.equal(noEvidence.status, 0, noEvidence.stderr);
  assert.match(noEvidence.output, /^enabled=false$/m);

  // Unsigned SIGNING_EVIDENCE.json skips cleanly
  const unsigned = runGate({
    evidence: { schema: 1, tag: 'v0.1.0', file: 'Tower_0.1.0_universal.dmg', sha256: validSha, signed: false },
  });
  assert.equal(unsigned.status, 0, unsigned.stderr);
  assert.match(unsigned.output, /^enabled=false$/m);

  // Valid signed SIGNING_EVIDENCE.json enables cask bump
  const signed = runGate({
    evidence: { schema: 1, tag: 'v0.1.0', file: 'Tower_0.1.0_universal.dmg', sha256: validSha, signed: true },
  });
  assert.equal(signed.status, 0, signed.stderr);
  assert.match(signed.output, /^enabled=true$/m);
  assert.match(signed.output, /^version=0\.1\.0$/m);
  assert.match(signed.output, new RegExp(`^evidence_sha256=${validSha}$`, 'm'));

  // Tag mismatch in SIGNING_EVIDENCE.json fails
  const badEvidence = runGate({
    evidence: { schema: 1, tag: 'v0.2.0', file: 'Tower_0.1.0_universal.dmg', sha256: validSha, signed: true },
  });
  assert.notEqual(badEvidence.status, 0);

  // Injection-safe cask bump
  const runBump = (version, sha) => {
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'tower-bump-'));
    try {
      const binDir = path.join(tmp, 'bin');
      fs.mkdirSync(binDir, { recursive: true });
      fs.mkdirSync(path.join(tmp, 'packaging/homebrew'), { recursive: true });
      fs.mkdirSync(path.join(tmp, 'tap/Casks'), { recursive: true });
      fs.copyFileSync(path.join(repoRoot, 'packaging/homebrew/tower.rb'), path.join(tmp, 'packaging/homebrew/tower.rb'));
      fs.writeFileSync(path.join(binDir, 'git'), '#!/usr/bin/env bash\nexit 0\n', { mode: 0o755 });
      const res = spawnSync('bash', ['-e', '-c', bumpStep.run], {
        cwd: tmp,
        env: {
          ...process.env,
          PATH: `${binDir}:${process.env.PATH}`,
          RELEASE_VERSION: version,
          DMG_SHA256: sha,
        },
        encoding: 'utf8',
      });
      const caskPath = path.join(tmp, 'tap/Casks/tower.rb');
      return { status: res.status, stderr: res.stderr, cask: fs.existsSync(caskPath) ? fs.readFileSync(caskPath, 'utf8') : '' };
    } finally {
      fs.rmSync(tmp, { recursive: true, force: true });
    }
  };

  const bumpOk = runBump('0.2.0', validSha);
  assert.equal(bumpOk.status, 0, bumpOk.stderr);
  assert.match(bumpOk.cask, /  version "0\.2\.0"\n/);
  assert.match(bumpOk.cask, new RegExp(`  sha256 "${validSha}"\\n`));

  assert.notEqual(runBump('0.2.0$(id)', validSha).status, 0);
  assert.notEqual(runBump('0.2.0', 'not-a-sha').status, 0);
});

function makeMinisignKeypair(keyIdBytes = crypto.randomBytes(8)) {
  const { publicKey, privateKey } = crypto.generateKeyPairSync('ed25519');
  const rawPub = publicKey.export({ type: 'spki', format: 'der' }).subarray(-32);
  const pubPayload = Buffer.concat([Buffer.from('Ed', 'ascii'), keyIdBytes, rawPub]).toString('base64');
  const keyIdHex = Buffer.from(keyIdBytes).reverse().toString('hex').toUpperCase();
  const pubBox = `untrusted comment: minisign public key: ${keyIdHex}\n${pubPayload}\n`;
  return {
    keyId: keyIdBytes,
    privateKey,
    pubkeyBase64: Buffer.from(pubBox, 'utf8').toString('base64'),
    pubBox,
  };
}

test('updater signing requires both keys and verifies signature against TOWER_UPDATER_PUBKEY', () => {
  const release = loadWorkflow('release.yml');
  const updaterStep = getStep(release, 'sign-and-package', 'Sign updater archive and generate latest.json');

  const runUpdater = ({ privKey, pubKey, sigFactory = null }) => {
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'tower-updater-'));
    try {
      const binDir = path.join(tmp, 'bin');
      const runnerTemp = path.join(tmp, 'runner-temp');
      const npxLog = path.join(tmp, 'npx.log');
      fs.mkdirSync(binDir, { recursive: true });
      fs.mkdirSync(path.join(tmp, 'dist'), { recursive: true });
      fs.mkdirSync(path.join(runnerTemp, 'extracted-app/Tower.app/Contents'), { recursive: true });
      fs.writeFileSync(path.join(runnerTemp, 'extracted-app/Tower.app/Contents/Info.plist'), buildInfoPlist('0.2.0'));

      const sigHelper = path.join(tmp, 'sign-stub.mjs');
      if (sigFactory) {
        fs.writeFileSync(sigHelper, sigFactory);
      }

      const npxStub = `#!/usr/bin/env bash
echo "$@" >> "${npxLog}"
archive="\${@: -1}"
if [ -f "${sigHelper}" ]; then
  node "${sigHelper}" "$archive"
fi
`;
      fs.writeFileSync(path.join(binDir, 'npx'), npxStub, { mode: 0o755 });

      const res = spawnSync('bash', ['-e', '-c', updaterStep.run], {
        cwd: tmp,
        env: {
          ...process.env,
          PATH: `${binDir}:${process.env.PATH}`,
          RUNNER_TEMP: runnerTemp,
          VERSION: '0.2.0',
          REPO_URL: 'https://github.com/beautifulrem/tower',
          TAURI_SIGNING_PRIVATE_KEY: privKey,
          TAURI_SIGNING_PRIVATE_KEY_PASSWORD: '',
          TOWER_UPDATER_PUBKEY: pubKey,
        },
        encoding: 'utf8',
      });
      const latestPath = path.join(tmp, 'dist/latest.json');
      return {
        status: res.status,
        stdout: res.stdout,
        stderr: res.stderr,
        npxCalled: fs.existsSync(npxLog),
        latest: fs.existsSync(latestPath) ? JSON.parse(fs.readFileSync(latestPath, 'utf8')) : null,
      };
    } finally {
      fs.rmSync(tmp, { recursive: true, force: true });
    }
  };

  // Both unset -> skip cleanly
  const skipped = runUpdater({ privKey: '', pubKey: '' });
  assert.equal(skipped.status, 0, skipped.stderr);
  assert.equal(skipped.npxCalled, false);
  assert.equal(skipped.latest, null);

  // Partial config -> fail fast with ::error::
  const onlyPriv = runUpdater({ privKey: 'secret-key', pubKey: '' });
  assert.notEqual(onlyPriv.status, 0);
  assert.match(onlyPriv.stderr, /::error::Partial updater signing configuration/);
  assert.equal(onlyPriv.npxCalled, false);
  assert.equal(onlyPriv.latest, null);

  const onlyPub = runUpdater({ privKey: '', pubKey: 'dW50cnVzdGVk' });
  assert.notEqual(onlyPub.status, 0);
  assert.match(onlyPub.stderr, /::error::Partial updater signing configuration/);
  assert.equal(onlyPub.npxCalled, false);
  assert.equal(onlyPub.latest, null);

  // Build helper script that signs the tarball with a specific private key
  const makeStubScript = (keypair, opts = {}) => {
    const privPem = keypair.privateKey.export({ type: 'pkcs8', format: 'pem' });
    const keyIdHex = (opts.keyIdOverride || keypair.keyId).toString('hex');
    return `import crypto from 'node:crypto';
import fs from 'node:fs';
const archive = process.argv[2];
const bytes = fs.readFileSync(archive);
const alg = ${JSON.stringify(opts.alg || 'ED')};
const data = alg === 'ED' ? crypto.createHash('blake2b512').update(bytes).digest() : bytes;
const priv = crypto.createPrivateKey(${JSON.stringify(privPem)});
const sigBytes = crypto.sign(null, data, priv);
const sigLine = Buffer.concat([Buffer.from(alg, 'ascii'), Buffer.from(${JSON.stringify(keyIdHex)}, 'hex'), sigBytes]).toString('base64');
const trusted = 'timestamp:1700000000\\tfile:Tower.app.tar.gz\\tprehashed';
const globalData = Buffer.concat([sigBytes, Buffer.from(${opts.tamperGlobal ? 'trusted + "-bad"' : 'trusted'}, 'utf8')]);
const globalSig = crypto.sign(null, globalData, priv).toString('base64');
const box = ['untrusted comment: signature from tauri secret key', sigLine, 'trusted comment: ' + trusted, globalSig].join('\\n') + '\\n';
fs.writeFileSync(archive + '.sig', Buffer.from(box, 'utf8').toString('base64'));
`;
  };

  const kpA = makeMinisignKeypair();
  const kpB = makeMinisignKeypair();

  // Matching keypair succeeds and writes latest.json (ED prehashed)
  const valid = runUpdater({
    privKey: 'secret-key',
    pubKey: kpA.pubkeyBase64,
    sigFactory: makeStubScript(kpA),
  });
  assert.equal(valid.status, 0, valid.stderr);
  assert.equal(valid.npxCalled, true);
  assert.equal(valid.latest?.version, '0.2.0');
  assert.ok(valid.latest?.platforms['darwin-aarch64']?.signature);
  assert.ok(valid.latest?.platforms['darwin-x86_64']?.signature);

  // Mismatched keypair (different key ID) fails before writing latest.json
  const mismatchId = runUpdater({
    privKey: 'secret-key',
    pubKey: kpB.pubkeyBase64,
    sigFactory: makeStubScript(kpA),
  });
  assert.notEqual(mismatchId.status, 0);
  assert.match(mismatchId.stderr, /::error::Updater signature key ID/);
  assert.equal(mismatchId.latest, null);

  // Mismatched keypair (same key ID, wrong Ed25519 key) fails cryptographic verify
  const mismatchSig = runUpdater({
    privKey: 'secret-key',
    pubKey: kpB.pubkeyBase64,
    sigFactory: makeStubScript(kpA, { keyIdOverride: kpB.keyId }),
  });
  assert.notEqual(mismatchSig.status, 0);
  assert.match(mismatchSig.stderr, /::error::Updater archive signature verification failed/);
  assert.equal(mismatchSig.latest, null);

  // Tampered global signature fails before writing latest.json
  const badGlobal = runUpdater({
    privKey: 'secret-key',
    pubKey: kpA.pubkeyBase64,
    sigFactory: makeStubScript(kpA, { tamperGlobal: true }),
  });
  assert.notEqual(badGlobal.status, 0);
  assert.match(badGlobal.stderr, /::error::Updater trusted comment global signature verification failed/);
  assert.equal(badGlobal.latest, null);
});

test('sign-and-package staples Tower.app before copying into DMG stage when notarizing', () => {
  const release = loadWorkflow('release.yml');
  const signStep = getStep(release, 'sign-and-package', 'Sign, notarize, and package universal DMG');

  const runSign = ({ withNotarization }) => {
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'tower-sign-'));
    try {
      const binDir = path.join(tmp, 'bin');
      const runnerTemp = path.join(tmp, 'runner-temp');
      const ghOutput = path.join(tmp, 'github_output');
      const logFile = path.join(tmp, 'ops.log');
      fs.mkdirSync(binDir, { recursive: true });
      fs.mkdirSync(path.join(runnerTemp, 'extracted-app/Tower.app/Contents'), { recursive: true });
      fs.writeFileSync(path.join(runnerTemp, 'extracted-app/Tower.app/Contents/Info.plist'), buildInfoPlist('0.2.0'));
      fs.writeFileSync(ghOutput, '');

      const writeStub = (name, body) =>
        fs.writeFileSync(path.join(binDir, name), `#!/usr/bin/env bash\n${body}\n`, { mode: 0o755 });

      writeStub('security', `echo "security $*" >> "${logFile}"`);
      writeStub(
        'codesign',
        `echo "codesign $*" >> "${logFile}"
if [ "$1" = "-dv" ]; then
  echo "Authority=Developer ID Application: Tower Test (TEAMID)" >&2
fi`,
      );
      writeStub(
        'ditto',
        `echo "ditto $*" >> "${logFile}"
touch "\${@: -1}"`,
      );
      writeStub(
        'xcrun',
        `echo "xcrun $*" >> "${logFile}"
if [ "$1" = "stapler" ] && [ "$2" = "staple" ] && [ -d "$3" ]; then
  echo "stapled" > "$3/Contents/CodeResources.stapled"
fi`,
      );
      writeStub(
        'hdiutil',
        `echo "hdiutil $*" >> "${logFile}"
src=""
out=""
while [ $# -gt 0 ]; do
  case "$1" in
    -srcfolder) src="$2"; shift 2 ;;
    *) out="$1"; shift ;;
  esac
done
if [ -f "$src/Tower.app/Contents/CodeResources.stapled" ]; then
  echo "dmg-contains-stapled-app" >> "${logFile}"
else
  echo "dmg-contains-unstapled-app" >> "${logFile}"
fi
echo "fake-dmg" > "$out"`,
      );
      writeStub(
        'shasum',
        `echo "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  Tower_0.2.0_universal.dmg"`,
      );

      const res = spawnSync('bash', ['-e', '-c', signStep.run], {
        cwd: tmp,
        env: {
          ...process.env,
          PATH: `${binDir}:${process.env.PATH}`,
          RUNNER_TEMP: runnerTemp,
          GITHUB_OUTPUT: ghOutput,
          VERSION: '0.2.0',
          APPLE_CERTIFICATE: Buffer.from('fake-p12').toString('base64'),
          APPLE_CERTIFICATE_PASSWORD: 'pw',
          APPLE_SIGNING_IDENTITY: 'Developer ID Application: Tower Test (TEAMID)',
          APPLE_API_KEY: withNotarization ? 'KEYID123' : '',
          APPLE_API_ISSUER: withNotarization ? 'issuer-uuid' : '',
          APPLE_API_KEY_PATH: withNotarization ? '-----BEGIN PRIVATE KEY-----\nfake\n-----END PRIVATE KEY-----' : '',
          APPLE_TEAM_ID: 'TEAMID',
        },
        encoding: 'utf8',
      });
      const ops = fs.existsSync(logFile) ? fs.readFileSync(logFile, 'utf8').trim().split('\n') : [];
      return {
        status: res.status,
        stderr: res.stderr,
        ops,
        output: fs.readFileSync(ghOutput, 'utf8'),
        appZipExists: fs.existsSync(path.join(runnerTemp, 'Tower.app.zip')),
      };
    } finally {
      fs.rmSync(tmp, { recursive: true, force: true });
    }
  };

  // With notarization credentials: zip -> notarize zip -> staple+validate app -> create DMG (with stapled app) -> codesign DMG -> notarize+staple+validate DMG
  const notarized = runSign({ withNotarization: true });
  assert.equal(notarized.status, 0, notarized.stderr);
  assert.match(notarized.output, /^signed=true$/m);
  assert.match(notarized.output, /^notarized=true$/m);
  assert.equal(notarized.appZipExists, false, 'Tower.app.zip must be cleaned up on exit');
  assert.ok(notarized.ops.includes('dmg-contains-stapled-app'), 'DMG must be built from the stapled Tower.app');

  const idxDitto = notarized.ops.findIndex((l) => l.startsWith('ditto -c -k --keepParent ') && l.endsWith('Tower.app.zip'));
  const idxNotaryApp = notarized.ops.findIndex((l) => l.startsWith('xcrun notarytool submit ') && l.includes('Tower.app.zip'));
  const idxStapleApp = notarized.ops.findIndex((l) => l.startsWith('xcrun stapler staple ') && l.endsWith('/Tower.app'));
  const idxValidateApp = notarized.ops.findIndex((l) => l.startsWith('xcrun stapler validate ') && l.endsWith('/Tower.app'));
  const idxHdiutil = notarized.ops.findIndex((l) => l.startsWith('hdiutil create '));
  const idxNotaryDmg = notarized.ops.findIndex((l) => l.startsWith('xcrun notarytool submit dist/Tower_0.2.0_universal.dmg'));
  const idxStapleDmg = notarized.ops.findIndex((l) => l === 'xcrun stapler staple dist/Tower_0.2.0_universal.dmg');
  const idxValidateDmg = notarized.ops.findIndex((l) => l === 'xcrun stapler validate dist/Tower_0.2.0_universal.dmg');

  assert.ok(idxDitto >= 0, 'expected ditto to zip Tower.app');
  assert.ok(idxDitto < idxNotaryApp, 'ditto must run before notarizing Tower.app.zip');
  assert.ok(idxNotaryApp < idxStapleApp, 'notarytool submit app zip must run before stapling Tower.app');
  assert.ok(idxStapleApp < idxValidateApp, 'stapler staple Tower.app must run before stapler validate Tower.app');
  assert.ok(idxValidateApp < idxHdiutil, 'Tower.app must be stapled and validated before hdiutil creates DMG');
  assert.ok(idxHdiutil < idxNotaryDmg, 'DMG must be created before notarizing DMG');
  assert.ok(idxNotaryDmg < idxStapleDmg, 'DMG must be notarized before stapling DMG');
  assert.ok(idxStapleDmg < idxValidateDmg, 'DMG must be stapled before validating DMG');

  // Without notarization credentials: fallback creates & codesigns DMG without ditto/xcrun, signed=true, notarized=false
  const signedOnly = runSign({ withNotarization: false });
  assert.equal(signedOnly.status, 0, signedOnly.stderr);
  assert.match(signedOnly.output, /^signed=true$/m);
  assert.match(signedOnly.output, /^notarized=false$/m);
  assert.ok(signedOnly.ops.includes('dmg-contains-unstapled-app'));
  assert.equal(signedOnly.ops.some((l) => l.startsWith('ditto ')), false);
  assert.equal(signedOnly.ops.some((l) => l.startsWith('xcrun ')), false);
});

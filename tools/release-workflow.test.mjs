import test from 'node:test';
import assert from 'node:assert/strict';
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

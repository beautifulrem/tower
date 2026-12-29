# Releasing Tower

Tower has two kinds of release:

- **Nightly** (`.github/workflows/nightly.yml`): commits on `main` that pass CI are published as GitHub prereleases, automatically; when several land close together, usually only the newest is built (see **When** below for the exception). This is what users install today.
- **Stable** (`.github/workflows/release.yml`): built when a `v*` tag is pushed, as a draft GitHub release you check and publish. There is none yet.

Both build a universal (Apple silicon + Intel) `.dmg`. A stable release is signed and notarized when the repository secrets below are set; a nightly never is.

## Nightly builds

- **When.** CI finishing green on a push to `main` starts the workflow (`workflow_run`), which builds the commit CI tested, after checking that it is on `main`'s first-parent line (a tag named `main` also reports the branch `main`). Pull requests, forks and failed or cancelled CI runs publish nothing, and their runs cannot take a waiting nightly's place. Not every commit gets a nightly of its own: CI cancels a `main` run when a newer push arrives, and while one nightly builds, the last run to arrive replaces the one still waiting. That is normally the newer commit's, but re-running an older commit's CI can displace a newer one's waiting nightly: re-run the newer commit's CI (or the Nightly run) to get it back. The next nightly's notes list the commits that got none (the first nightly, with no earlier one to count from, lists only its own commit).
- **Version and tag.** `tools/nightly-version.sh`: the next patch after the version in the manifests, then `-nightly.N`, where N counts the commits on `main`'s first-parent line, e.g. `0.1.1-nightly.305` after 0.1.0. Semver puts it above the last release, below the next one, and above every earlier nightly. The workflow writes it into `Cargo.toml`, `tauri.conf.json` and `package.json` for that build only, so the About box, Settings and diagnostics show it; it is never committed. The tag is the version itself, without `v`, so it never starts `release.yml`, and it points at the commit that was built: if a tag or a published release of that name already points elsewhere, the run fails instead.
- **What is published.** A prerelease (never marked latest) with the `.dmg` and its `SHA256SUMS`. Its notes link the commit, list the pull requests and commits since the previous nightly, carry the `[Unreleased]` section of `CHANGELOG.md`, and say how to open an unsigned build and how to go back. The release is uploaded as a draft and published only when every file is there.
- **Signing.** Always ad hoc, never with the Developer ID, whatever secrets are set: the build runs the project's and its dependencies' build scripts, and every merge to `main` starts one with nobody watching, so it gets no signing credentials. (Ad hoc rather than none: an Apple silicon Mac calls an app with no signature at all damaged, with no way to open it.) macOS still refuses it the first time, and the notes say to choose **Open Anyway** in System Settings → Privacy & Security. Signing nightlies needs a separate step that runs none of that code (see the gaps below).
- **No update check.** Nightlies are built without the update-signing key, so Settings → Check for updates says the updater is not configured; users download newer nightlies themselves. The in-app updater reads the stable channel only (`releases/latest`, which skips prereleases).
- **Going back.** Every nightly stays downloadable until it is pruned: a last job keeps the newest 30 (`KEEP`) and deletes older nightly releases with their tags; nothing else is touched. Tower's database migrates forward only, so a build older than one that changed the schema refuses to open `~/.tower` and says why; it does not damage it.
- **Permissions.** The build job, which runs the project's and its dependencies' build scripts, has a read-only token and no secrets. Only the publish and prune jobs can write releases, and they run nothing from the repository. Every action is pinned to a commit.
- **Re-running.** Re-running a failed nightly is safe: a version already published is not built again (only pruned), and a draft a failed upload left behind is replaced.

## One-time setup (maintainer)

1. **Apple Developer ID.** A paid Apple Developer account with a *Developer ID Application* certificate.
2. **Repository secrets** (Settings → Secrets and variables → Actions):

   | Secret | What it is |
   |---|---|
   | `APPLE_CERTIFICATE` | The Developer ID certificate and key exported as `.p12`, base64-encoded |
   | `APPLE_CERTIFICATE_PASSWORD` | The `.p12` export password |
   | `APPLE_SIGNING_IDENTITY` | e.g. `Developer ID Application: Your Name (TEAMID)` |
   | `APPLE_API_ISSUER`, `APPLE_API_KEY`, `APPLE_API_KEY_PATH`, `APPLE_TEAM_ID` | An App Store Connect API key for notarization. The workflow passes these through as they are; it does not write a key file on the runner, and it does not pass `APPLE_ID` / `APPLE_PASSWORD`. Confirm notarization on the first signed release (see below) |
   | `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | The update-signing key pair's private half (`pnpm tauri signer generate`) |
   | `TOWER_UPDATER_PUBKEY` | Its public half. It is compiled into the app (`src-tauri/src/updater.rs`); the workflow also writes it into the generated `tauri.updater.json` |
   | `HOMEBREW_TAP_TOKEN` | Optional: a token that may push to the tap repository |

   Without the Apple secrets the release is unsigned and its notes say so. Without both update-signing secrets the app never checks for updates. Nightly builds use none of these secrets.
3. **Homebrew tap** (optional): a repository `homebrew-tower` with `Casks/tower.rb` from `packaging/homebrew/tower.rb`. With `HOMEBREW_TAP_TOKEN` set, the workflow's `homebrew-cask` job bumps it.

## Each release

1. Move the `[Unreleased]` section of `CHANGELOG.md` under a new `## [x.y.z] — YYYY-MM-DD` heading; bump `version` in `apps/desktop/src-tauri/tauri.conf.json`, `apps/desktop/package.json` and the workspace `Cargo.toml` (the three must agree, or nightly builds stop). From that commit on, nightlies are prereleases of x.y.(z+1).
2. `pnpm check` must pass locally; CI must be green on `main`.
3. Tag and push: `git tag vX.Y.Z && git push origin vX.Y.Z`. A `preflight` job validates `vX.Y.Z` syntax and exact version equality across `apps/desktop/src-tauri/tauri.conf.json`, `apps/desktop/package.json`, and `Cargo.toml` before dependency install or the macOS build starts.
4. When the workflow finishes, open the draft release, check the notes and the `.dmg` (install it on a clean account: it should open without a Gatekeeper warning when signed), then publish. The draft release includes `SHA256SUMS` and `SIGNING_EVIDENCE.json` alongside the `.dmg`, and the workflow records a GitHub SLSA build provenance attestation for the universal `.dmg`. Users and maintainers can verify a downloaded installer with:
   - Checksum: `shasum -a 256 -c SHA256SUMS`
   - Provenance: `gh attestation verify Tower_X.Y.Z_universal.dmg --repo beautifulrem/tower`
5. The cask: `homebrew-cask` runs only after a non-draft, non-prerelease `vX.Y.Z` release is published (never on drafts, nightly prereleases, or unsigned builds), and serializes tap updates so concurrent publications do not race. With `HOMEBREW_TAP_TOKEN`, it requires positive signing evidence (`SIGNING_EVIDENCE.json` reporting `signed: true` for that tag and `.dmg`), downloads the published `.dmg` and `SHA256SUMS`, verifies the downloaded `.dmg`'s computed SHA-256 matches both the unique `SHA256SUMS` entry and `SIGNING_EVIDENCE.json`, and only then updates `Casks/tower.rb` in `beautifulrem/homebrew-tower` from `packaging/homebrew/tower.rb` (leaving a newer version already in the tap untouched if an older release is published late). Without the token, set `version` and `sha256` by hand (`shasum -a 256 Tower_X.Y.Z_universal.dmg`).

## Known gaps in the release workflow

These need a change to `.github/workflows/release.yml` or the repository settings:

- **Notarization.** It is unproven: no release has been signed yet. On the first one, check `xcrun stapler validate` and `spctl -a -vv` on the `.dmg`'s app.
- **Tags.** Any tag can start a release: no ruleset limits tags to commits on `main` that passed CI.
- **Actions.** `release.yml` still references some existing build actions by major tag rather than pinned to a commit SHA (`nightly.yml` and the newly added integrity steps pin them).
- **Signing credentials and build scripts.** `release.yml` gives the Apple secrets to the step that runs `tauri build`, and so to every build script and Vite plugin. A tag push is a maintainer's act, but the signing should still move to a step that runs none of that code; that step is also what signed nightlies would need.
- **Unsigned notice.** The stable release's notes say to right-click Tower.app and choose Open, which macOS 15 and later no longer allow for an app that is not notarized; `nightly.yml` says Open Anyway, and signs ad hoc.
- **Nightly updates.** There is no nightly update channel: `releases/latest/download/latest.json` skips prereleases, and nightlies carry no update key.

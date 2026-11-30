# Releasing Tower

Tower has two kinds of release:

- **Nightly** (`.github/workflows/nightly.yml`): every commit on `main` that passes CI is published as a GitHub prerelease, automatically. This is what users install today.
- **Stable** (`.github/workflows/release.yml`): built when a `v*` tag is pushed, as a draft GitHub release you check and publish. There is none yet.

Both build a universal (Apple silicon + Intel) `.dmg`; whether it is signed and notarized depends on the repository secrets below.

## Nightly builds

- **When.** CI finishing green on a push to `main` starts the workflow (`workflow_run`), which builds the commit CI tested. Pull requests, forks and failed or cancelled CI runs publish nothing. CI cancels a `main` run when a newer push arrives, so such a commit gets no nightly of its own; the next nightly's notes list it. One nightly builds at a time, and a newer commit's build replaces an older one still waiting.
- **Version and tag.** `tools/nightly-version.sh`: the next patch after the version in the manifests, then `-nightly.N`, where N counts the commits on `main`'s first-parent line, e.g. `0.1.1-nightly.305` after 0.1.0. Semver puts it above the last release, below the next one, and above every earlier nightly. The workflow writes it into `Cargo.toml`, `tauri.conf.json` and `package.json` for that build only, so the About box, Settings and diagnostics show it; it is never committed. The tag is the version itself, without `v`, so it never starts `release.yml`, and it points at the commit that was built.
- **What is published.** A prerelease (never marked latest) with the `.dmg` and its `SHA256SUMS`. Its notes link the commit, list the pull requests and commits since the previous nightly, carry the `[Unreleased]` section of `CHANGELOG.md`, and say how to open an unsigned build and how to go back. The release is uploaded as a draft and published only when every file is there.
- **Signing.** With the Apple secrets set, the same Developer ID signing and notarization as a stable release. Without them the app is signed ad hoc (an Apple silicon Mac calls an app with no signature at all damaged, with no way to open it): macOS still refuses it the first time, and the notes say to choose **Open Anyway** in System Settings → Privacy & Security.
- **No update check.** Nightlies are built without the update-signing key, so Settings → Check for updates says the updater is not configured; users download newer nightlies themselves. The in-app updater reads the stable channel only (`releases/latest`, which skips prereleases).
- **Going back.** Every nightly stays downloadable until it is pruned: the workflow keeps the newest 30 (`KEEP`) and deletes older nightly releases with their tags; nothing else is touched. Tower's database migrates forward only, so a build older than one that changed the schema refuses to open `~/.tower` and says why; it does not damage it.
- **Permissions.** The build job, which runs the project's and its dependencies' build scripts, has a read-only token. Only the publish job can write releases, and it runs nothing from the repository.
- **Re-running.** Re-running a failed nightly is safe: a version already published is skipped, and a draft a failed upload left behind is replaced.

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

   Without the Apple secrets the release is unsigned and its notes say so. Without both update-signing secrets the app never checks for updates. Nightly builds use the Apple secrets but never the update-signing ones.
3. **Homebrew tap** (optional): a repository `homebrew-tower` with `Casks/tower.rb` from `packaging/homebrew/tower.rb`. With `HOMEBREW_TAP_TOKEN` set, the workflow's `homebrew-cask` job bumps it.

## Each release

1. Move the `[Unreleased]` section of `CHANGELOG.md` under a new `## [x.y.z] — YYYY-MM-DD` heading; bump `version` in `apps/desktop/src-tauri/tauri.conf.json`, `apps/desktop/package.json` and the workspace `Cargo.toml` (the three must agree, or nightly builds stop). From that commit on, nightlies are prereleases of x.y.(z+1).
2. `pnpm check` must pass locally; CI must be green on `main`.
3. Tag and push: `git tag vX.Y.Z && git push origin vX.Y.Z`.
4. When the workflow finishes, open the draft release, check the notes and the `.dmg` (install it on a clean account: it should open without a Gatekeeper warning when signed), then publish.
5. The cask: with `HOMEBREW_TAP_TOKEN` the workflow sets `version` and `sha256` itself. It does so while the release is still a draft, so the cask's download link works only once you publish. Without the token, set them by hand (`shasum -a 256 Tower_X.Y.Z_universal.dmg`).

## Known gaps in the release workflow

These need a change to `.github/workflows/release.yml` or the repository settings:

- **Notarization.** It is unproven: no release has been signed yet. On the first one, check `xcrun stapler validate` and `spctl -a -vv` on the `.dmg`'s app.
- **The cask.** It is bumped while the release is a draft, and for unsigned builds too.
- **Versions.** Nothing checks that the tag matches the version in `tauri.conf.json`, `Cargo.toml` and `package.json`.
- **Tags.** Any tag can start a release: no ruleset limits tags to commits on `main` that passed CI.
- **Actions.** They are referenced by major tag rather than pinned to a commit SHA (in `nightly.yml` too).
- **Unsigned notice.** The stable release's notes say to right-click Tower.app and choose Open, which macOS 15 and later no longer allow for an app that is not notarized; `nightly.yml` says Open Anyway, and builds without a Developer ID ad hoc.
- **Nightly updates.** There is no nightly update channel: `releases/latest/download/latest.json` skips prereleases, and nightlies carry no update key.

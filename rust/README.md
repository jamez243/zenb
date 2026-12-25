# Zen Rust Workspace

This workspace hosts the Rust ports of pure Zen Browser logic, build/maintenance tooling, and the upstream synchronization CLI. Firefox/Gecko remains the browser engine; browser-facing Rust logic compiles to `wasm32-unknown-unknown` and is loaded synchronously by `src/zen/common/sys/ZenRust.sys.mjs`.

## Crates

| Crate | Purpose |
| --- | --- |
| `zen-routing` | Pure Space Routing rules, URL normalization, tab skip checks, container override policy, and cached routing table evaluation (uses Gecko's `RegExp` on `wasm32` so regex engine stays out of the Wasm bundle). |
| `zen-core` | Split-view layout tree construction/geometry/resize/move math (`ZenViewSplitter.mjs`), Boosts Oklab color filtering (`nsZenBoostsColorFilter.cpp`) and share/CSS/selector/filename sanitization (`ZenBoostsManager.sys.mjs`), zero-dependency SHA-1/SHA-256/base64/canonical JSON (`crypto`), share URL/schema/hash/cache/manager logic (`ZenShareClient.sys.mjs`, `ZenShareManager.mjs`), Zen Mods sanitization/versioning/URL/OS-filter/stylesheet assembly (`ZenMods.mjs`), RSS and GitHub live-folder filtering/query/options and manager reconciliation (`RssLiveFolder.sys.mjs`, `GithubLiveFolder.sys.mjs`, `ZenLiveFoldersManager.sys.mjs`), Spaces Sync icon/digest/diff/projection/applier logic (`ZenSpacesSyncModel.sys.mjs`, `ZenSpacesSyncApplier.sys.mjs`), workspace gradient/Oklab/Display-P3/contrast/HSL/HSB/hex/wave math (`ZenGradientGenerator.mjs`), URL bar learner/site-search/action-scoring/sidebar/spaces/controller/site-data logic (`ZenUBResultsLearner.sys.mjs`, `ZenSiteSearch.sys.mjs`, `ZenUBActionsProvider.sys.mjs`, `ZenUBSidebarProvider.sys.mjs`, `ZenUBSpacesProvider.sys.mjs`, `ZenUrlbarController.mjs`, `ZenSiteDataPanel.sys.mjs`), keyboard shortcut modifier/conflict logic (`ZenKeyboardShortcuts.sys.mjs`), Arc sidebar and bookmark migration parsing/theme conversion (`ZenMigrationUtils.sys.mjs`), Google/Calendar/Gmail/GitHub Pulls/Figma/Notion integration parsing and `SAPISIDHASH` signing (`src/zen/integrations/providers/*`), library file classification and download formatting (`ZenLibraryUtils.sys.mjs`), little-window sizing/placement/features math (`ZenLittleWindow.sys.mjs`), session backup/window/tab-dedup/migration selection (`ZenSessionManager.sys.mjs`), media card formatting/PiP/visibility/stack layout (`ZenMediaController.sys.mjs`), browser-toolbar/portrait-capture URI/color/address/layout math (`ZenBrowserToolbar.sys.mjs`, `ZenPortraitCapture.sys.mjs`), spring physics/arc keyframes/popup placement/XUL escaping/swipe kinematics (`ZenUIManager.mjs`, `ZenGlanceManager.mjs`, `ZenDownloadAnimation.mjs`, `ZenSpacesSwipe.mjs`, `ZenSpaceAddSwipe.mjs`), WHATWG encoding label normalization and HTML charset sniffing (`ZenContainerFetch.sys.mjs`), and settings shortcut-key/pointer-lean/conflict/trigger/pane-filter helpers (`ZenSettingsShortcuts.mjs`, `ZenSettingsLinks.mjs`, `ZenSettingsFilter.mjs`). |
| `zen-tokens` | Compiles `src/zen/tokens/**/*.tokens.json` into `zen-tokens.css`, `tokens-studio.json`, and Rust token tables (`--check` verifies byte-for-byte parity; supports `--help`). |
| `zen-dumps` | Filters `configs/dumps/*.json` into Firefox remote settings dumps (`scripts/update_service_dumps.py` replacement; supports `--help`). |
| `zen-localizations` | Maintains `CFBundleLocalizations` in `src/browser/app/macbuild/Contents/Info-plist-in.patch` idempotently on both unpatched and patched templates (`scripts/update_mac_localizations.py` replacement; supports `--check` and `--help`). |
| `zen-generate` | Translates `surfer.json`, `prefs/**/*.yaml`, `src/zen/urlbar/ZenSiteSearchDump.json`, and the `ZenUpdates.mjs` notification policy (fail-closed) into deterministic Rust source. |
| `zen-upstream` | Holds the generated upstream snapshot (`src/generated.rs`) separately from fork overrides. |
| `zen-sync` | Tracks `zen-browser/desktop` `dev`, validates/applies supported Rust and data updates (`prefs/`, `src/zen/tokens/`, `src/zen/urlbar/ZenSiteSearchDump.json`) without checking out untrusted upstream code, and flags remaining diffs for manual review with crate hints. |
| `zen-browser` | Shared JSON dispatcher (`rlib` + `cdylib`) wired into Gecko via `ZenRust.sys.mjs` and `scripts/build_rust.mjs`. |

## Common Commands

Run from the repository root:

```bash
npm run rust:build                  # Build release Wasm and write ignored ZenRustBinary.sys.mjs
npm run rust:test                   # Run all Rust tests, build Wasm, and run Node adapter tests
npm run tokens:rust -- --check      # Verify zen-tokens.css and tokens-studio.json match Rust output
npm run mac-localizations -- --check # Verify macOS Info.plist localization patch
npm run typecheck                   # Run TypeScript checks across src/zen
cargo fmt --manifest-path rust/Cargo.toml --all --check
cargo clippy --locked --manifest-path rust/Cargo.toml --workspace --all-targets -- -D warnings
```

## Upstream Synchronization (`zen-sync`)

`rust/reviewed-revision` tracks the last upstream `zen-browser/desktop` `dev` commit manually reviewed for JS, C++, patch, and asset changes. `rust/zen-upstream/src/generated.rs` records the upstream commit SHA used to generate the snapshot. Flags (`--rev <sha>`, `--with-data`, `-h`/`--help`) may be passed in any order:

```bash
npm run zen:sync -- check                          # Fetch upstream dev and report translatable + review items
npm run zen:sync -- verify                         # Verify generated.rs matches its recorded upstream revision
npm run zen:sync -- apply                          # Regenerate and validate generated.rs from upstream dev
npm run zen:sync -- apply --with-data              # Also sync prefs/, tokens/, and ZenSiteSearchDump.json (refuses dirty local files)
npm run zen:sync -- check --rev <40-hex-sha>       # Check against a locally available commit SHA
npm run zen:sync -- apply --with-data --rev <sha>  # Apply snapshot and data from a locally available commit SHA
```

Changes to `src/zen/common/modules/ZenUpdates.mjs` are parsed strictly: if constants or the notification guard change, generation fails closed until `zen-generate` is updated. Changes to `src/zen/urlbar/ZenSiteSearchDump.json` are validated for non-empty unique IDs, `https://` URLs containing `{searchTerms}`, and `#rrggbb` colors. Changes to `surfer.json`, JS, C++, patches, and assets always appear under `Review` with crate hints (including `ZenGradientGenerator.mjs`, `ZenSiteSearch.sys.mjs`, `ZenUBResultsLearner.sys.mjs`, `ZenUBActionsProvider.sys.mjs`, `ZenUBSidebarProvider.sys.mjs`, `ZenUBSpacesProvider.sys.mjs`, `ZenUrlbarController.mjs`, `ZenSiteDataPanel.sys.mjs`, `ZenKeyboardShortcuts.sys.mjs`, `ZenBoostsManager.sys.mjs`, `ZenShareClient.sys.mjs`, `ZenShareManager.mjs`, `share.schema.json`, `ZenMods.mjs`, `RssLiveFolder.sys.mjs`, `GithubLiveFolder.sys.mjs`, `ZenLiveFoldersManager.sys.mjs`, `ZenSpacesSyncModel.sys.mjs`, `ZenSpacesSyncApplier.sys.mjs`, `ZenMigrationUtils.sys.mjs`, `src/zen/integrations/providers/*`, `ZenLibraryUtils.sys.mjs`, `ZenLittleWindow.sys.mjs`, `ZenSessionManager.sys.mjs`, `ZenMediaController.sys.mjs`, `ZenBrowserToolbar.sys.mjs`, `ZenPortraitCapture.sys.mjs`, `ZenUIManager.mjs`, `ZenGlanceManager.mjs`, `ZenDownloadAnimation.mjs`, `ZenSpacesSwipe.mjs`, `ZenSpaceAddSwipe.mjs`, `ZenContainerFetch.sys.mjs`, `ZenSettingsShortcuts.mjs`, `ZenSettingsLinks.mjs`, and `ZenSettingsFilter.mjs`) so automated updates never silently acknowledge unported behavior.

The GitHub Actions workflow `.github/workflows/zen-rust.yml` runs the PR test suite and checks upstream `dev` daily, opening a PR on `automation/zen-rust-<sha>` whenever verified declarative updates are available.

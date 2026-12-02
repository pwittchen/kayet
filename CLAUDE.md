# CLAUDE.md

kayet is a minimalistic macOS text editor built with Rust + Tauri 2 and a CodeMirror 6 frontend.
`SPEC.md` is the source of truth for product behavior and design — read it before changing features.
`ARCH.md` describes the architecture (modules, IPC, data flows) — keep it in sync when changing them.

## Layout

- `core/` — Rust backend (Tauri app crate; the only Cargo workspace member)
  - `commands.rs` Tauri commands, `fs_ops.rs` file I/O, `workspace.rs` file tree,
    `markdown.rs` Markdown rendering (pulldown-cmark), `export.rs` PDF export (web view print operation), `search.rs` workspace-wide search, `git.rs` git status of the workspace files (file tree colors), `editorconfig.rs` `.editorconfig` rules for a file, `image_cache.rs` web images downloaded into `~/.kayet/cache/images/`, `recovery.rs` crash recovery backup, `update.rs` app update check / install and changelog (GitHub Releases), `menu.rs`, `chrome.rs`, `config.rs`,
    `cli.rs` installs the `kayet` shell command (launcher script in `core/cli/kayet`),
    `default_app.rs` makes kayet the default app for `.md` / `.txt` files (Launch Services)
- `ui/` — TypeScript frontend (vanilla TS, no framework), built by Vite into `dist/`
  - `bench.ts` self-measurement for `scripts/bench.mjs` (only active with `KAYET_BENCH` set),
    `startup.ts` shows the window once the first screen is painted,
    `editor.ts` CodeMirror setup, `markdown.ts` smart Markdown editing (lists, bold / italic, pasting), `languages.ts` code highlighting by file extension, `indent.ts` indentation detection and `.editorconfig` save rules, `folding.ts` code folding by indentation, `wrapindent.ts` hanging indent of soft-wrapped list items / quotes / indented lines, `symbols.ts` Go to Symbol outline, `preview.ts` Markdown preview, `presentation.ts` presentation mode (Markdown slides divided by `---`), `settings.ts` Settings panel (⌘,; changes applied immediately, `Edit as Text File` opens `config.toml`), `dropdown.ts` dropdown in kayet's style (palette-like list), `changelog.ts` What's New (release notes as Markdown, once after an update), `export.ts` HTML / PDF export (typography shared with the preview in `markdown-body.css`), `images.ts` web images shown from their downloaded copies, `tree.ts` file tree (with file type filter and git status colors), `fileicons.ts` file type icons of the file tree, `palette.ts` command palette (⌘K), file finder (⌘P), workspace search (⌘⇧F), Go to Line (⌃G) and Go to Symbol (⌘⇧R),
    `chrome.ts` auto-hiding window chrome, `api.ts` Tauri command bindings, `theme.css`

## Commands

```sh
npm ci                 # install frontend deps
npm run build          # type-check + build frontend into dist/ (required before cargo build)
cargo build --locked
cargo test --locked
npm test               # frontend tests (Vitest + happy-dom, ui/*.test.ts)
scripts/test.sh        # all checks: frontend build, cargo fmt --check, clippy, cargo test, npm test
npm run test:coverage       # frontend coverage report in coverage/ui/
npm run test:coverage:rust  # backend coverage report in coverage/rust/ (needs cargo-llvm-cov)
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings -W clippy::pedantic
npx tauri dev          # run the app in dev mode
npx tauri build --target aarch64-apple-darwin --bundles app
npx tauri build --no-bundle && npm run bench   # SPEC §13 performance checks (scripts/bench.mjs)
```

Releases: pushing a `vX.Y.Z` tag (done by the user) runs `.github/workflows/release.yml`, which
signs with the Developer ID, notarizes and publishes a `.dmg` to GitHub Releases.
Regular CI (`rust.yml`) builds stay unsigned.

The Rust crate embeds `dist/` at compile time, so always build the frontend first.
Target platforms are Apple Silicon and Intel macOS (a separate build and `.dmg` per architecture).

## Conventions

- Keep dependencies minimal; favor small binary size and instant startup.
- Follow the design language in `SPEC.md` (quiet, native, no unnecessary UI).
- Before marking a task as done, run `cargo fmt --check` and the `cargo clippy` command above
  (CI enforces both). If they report any warnings, fix them (don't silence them with `allow`
  unless there is no reasonable fix) and re-run until clean.

## Git

- Commit messages must NOT contain `Co-Authored-By` trailers or any other attribution to AI tools.
- Never run `git push` (or push in any other way); pushing is always left to the user.
- Never create git branches; commit everything directly to `master`.

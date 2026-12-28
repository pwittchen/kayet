# kayet architecture

This document describes how kayet is put together: the processes, the modules on each side
of the IPC boundary and how data flows between them. For product behavior and design see
[SPEC.md](SPEC.md); for build commands see [README.md](README.md).

## Overview

kayet is a single-window Tauri 2 app. A Rust backend (`core/`) owns everything that touches
the system: the file system, config, native menus and dialogs, Markdown rendering, search,
PDF printing and app updates. A vanilla TypeScript frontend (`ui/`) runs inside the macOS
WKWebView and owns everything the user sees and types into: the CodeMirror 6 editor, tabs,
file tree, preview, command palette and the auto-hiding chrome.

```
┌──────────────────────────────────────────────────────────────────────────────┐
│                          kayet.app  (single process)                         │
│                                                                              │
│  ┌──────────────────────────────┐          ┌──────────────────────────────┐  │
│  │  Frontend — ui/ (WKWebView)  │          │  Backend — core/ (Rust)      │  │
│  │                              │  invoke  │                              │  │
│  │  main.ts      app state,     │ ───────▶ │  commands.rs  #[command]s,   │  │
│  │               tabs, session  │          │               AppState       │  │
│  │  editor.ts    CodeMirror 6   │  events  │  main.rs      setup, window  │  │
│  │  preview.ts   Markdown pane  │ ◀─────── │               & menu events  │  │
│  │  tree.ts      file tree      │          │                              │  │
│  │  palette.ts   palette/search │          │  fs_ops · workspace · search │  │
│  │  chrome.ts    hover chrome   │          │  markdown · export · recovery│  │
│  │  export.ts    HTML / PDF     │          │  config · menu · chrome      │  │
│  │  api.ts       typed invoke() │          │  update · cli                │  │
│  └──────────────────────────────┘          └──────────────┬───────────────┘  │
│                                                           │                  │
└───────────────────────────────────────────────────────────┼──────────────────┘
                                                            │
           ┌──────────────────────┬─────────────────────────┼───────────────────┐
           ▼                      ▼                         ▼                   ▼
   ┌───────────────┐   ┌─────────────────────┐   ┌───────────────────┐  ┌──────────────┐
   │ File system   │   │ ~/.kayet/           │   │ macOS / AppKit    │  │ GitHub       │
   │ workspace +   │   │  config.toml        │   │ menus, dialogs,   │  │ Releases     │
   │ user-picked   │   │  workspace/         │   │ traffic lights,   │  │ (via curl,   │
   │ files         │   │  recovery/          │   │ Trash, print op   │  │  hdiutil …)  │
   └───────────────┘   └─────────────────────┘   └───────────────────┘  └──────────────┘
```

## Repository layout

```
kayet/
├── core/                   Rust backend — the Tauri app crate (only workspace member)
│   ├── src/
│   │   ├── main.rs         entry point: builder, setup, window / menu / open events
│   │   ├── commands.rs     every #[tauri::command] + AppState (access control, open queue)
│   │   ├── config.rs       ~/.kayet/config.toml load / save (TOML, serde defaults)
│   │   ├── workspace.rs    workspace resolution, list_dir, list_files, fs watcher
│   │   ├── git.rs          `git status` of the workspace (file tree colors)
│   │   ├── fs_ops.rs       read, atomic write, create, rename, trash, save image
│   │   ├── search.rs       workspace-wide literal text search
│   │   ├── editorconfig.rs .editorconfig lookup (folder and above, globs) for a file
│   │   ├── themes.rs       bundled themes (themes/, embedded) + ~/.kayet/themes/
│   │   ├── markdown.rs     pulldown-cmark → ammonia sanitizer, line anchors
│   │   ├── export.rs       PDF export through NSPrintOperation on the web view
│   │   ├── image_cache.rs  web images downloaded via curl into ~/.kayet/cache/images/
│   │   ├── recovery.rs     crash recovery backup (~/.kayet/recovery/buffer.json)
│   │   ├── update.rs       update check / install and changelog from GitHub Releases
│   │   ├── menu.rs         native menu bar, Open Recent, check items
│   │   ├── chrome.rs       traffic lights visibility, spell checking (objc2)
│   │   ├── cli.rs          installs the `kayet` shell command
│   │   └── default_app.rs  makes kayet the default app for .md / .txt (Launch Services)
│   ├── cli/kayet           shell launcher (→ `open -b com.github.pwittchen.kayet`)
│   ├── capabilities/       Tauri permissions
│   └── tauri.conf.json     window, CSP, asset protocol, bundle
├── ui/                     TypeScript frontend (no framework), built by Vite into dist/
│   ├── index.html          static DOM skeleton (sidebar, editor, preview, presentation, title bar)
│   ├── main.ts             app controller: tabs, open / save, autosave, recovery, commands
│   ├── api.ts              typed wrappers for backend commands + path helpers
│   ├── editor.ts           CodeMirror setup, settings, snapshots per tab
│   ├── markdown.ts         smart Markdown editing (lists, bold / italic, pasting images),
│   │                       Markdown detection for untitled documents
│   ├── languages.ts        code highlighting by file extension (lazy legacy modes),
│   │                       line comment fallbacks for Toggle Comment
│   ├── indent.ts           indentation detection, .editorconfig save rules
│   ├── folding.ts          code folding by indentation (code editor mode)
│   ├── wrapindent.ts       hanging indent of soft-wrapped list items, quotes, indented lines
│   ├── symbols.ts          Go to Symbol: Markdown headings, code definitions by pattern
│   ├── find.ts             in-document find / replace bar
│   ├── preview.ts          debounced preview rendering, links, scroll sync
│   ├── presentation.ts     presentation mode: slides split at `---`, rendered like the preview,
│   │                       revealed block by block / list item by list item
│   ├── changelog.ts        What's New: release notes as Markdown, once after an update
│   ├── about.ts            About: icon, version, What's New / update check, project links
│   ├── settings.ts         Settings panel: config controls, each change applied and saved at once
│   ├── dropdown.ts         dropdown drawn like kayet's controls (palette-like list), used by Settings and the tree's file type filter
│   ├── dialog.ts           in-app dialogs (sheets): unsaved changes, recovery, Trash, updates
│   ├── updates.ts          update dialogs for update://checked and update://failed
│   ├── highlight.ts        highlight.js for code blocks in the preview (lazy)
│   ├── export.ts           HTML / PDF export
│   ├── images.ts           web images → their downloaded copies (preview and export)
│   ├── tree.ts             file tree (with the file type filter, fed by `list_files`, and
│   │                       git status colors, fed by `git_status`)
│   ├── fileicons.ts        file type icons for the tree (by file name / extension)
│   ├── palette.ts          command palette, file finder, workspace search, tab list, Go to Line /
│   │                       Symbol (live items from the query; highlight hook for theme previews)
│   ├── chrome.ts           auto-hiding title bar and left-edge handle
│   ├── theme.ts            palette/mode resolution, token allowlist, apply / clear
│   ├── stats.ts            word count
│   ├── bench.ts            self-measurement (only with KAYET_BENCH set)
│   ├── startup.ts          shows the window once init has painted its first screen
│   └── theme.css, markdown-body.css
├── scripts/                dev.mjs (Vite launcher), bench.mjs (SPEC §13 checks)
├── website/                wittchen.io/p/kayet
└── .github/workflows/      rust.yml (CI), release.yml (sign + notarize + publish + update Homebrew cask)
```

## Build pipeline

The frontend is compiled first and embedded into the Rust binary at compile time, so the
shipped app is one executable with no external web assets.

```
  ui/*.ts, *.css, index.html
            │
            │  npm run build   (tsc --noEmit && vite build)
            ▼
         dist/  ─────────────────────────┐
                                         │  embedded by tauri::generate_context!()
  core/src/*.rs ──── cargo build ────────┤
                                         ▼
                              target/release/kayet
                                         │
                                         │  npx tauri build --bundles app / dmg
                                         ▼
                                   kayet.app  (+ .dmg)
                                         │
                                         │  release.yml on a vX.Y.Z tag:
                                         │  aarch64 + x86_64: codesign → notarize → staple
                                         ▼
                                  GitHub Releases
                                         │
                                         │  starts Update formulae in pwittchen/homebrew-tap
                                         ▼
                                  Casks/kayet.rb bumped
```

In dev mode (`npx tauri dev`) the web view loads from the Vite dev server on
`localhost:1420` instead of `dist/`, so frontend changes hot-reload.

## Frontend ↔ backend communication

There are exactly two channels:

- **Commands** (frontend → backend): `invoke()` calls, all wrapped in `ui/api.ts` and handled
  in `core/src/commands.rs`. Most take JSON arguments. File contents, saves, pasted images and
  recovery backups travel as **raw bytes** (with metadata in `kayet-*` request headers),
  because encoding multi-MB strings as JSON is slow.
- **Events** (backend → frontend): `app.emit(...)`, subscribed with `listen()` in `main.ts`.

```
  Frontend (ui/)                                              Backend (core/)
  ──────────────                                              ───────────────

  api.readFile(path) ──────── invoke("read_file") ─────────▶  authorize → fs_ops::read_file
                     ◀──────── ArrayBuffer (UTF-8) ─────────
  api.writeFile(p, s) ─────── invoke("write_file",           authorize → fs_ops::write_atomic
                               bytes, kayet-path header) ─▶
  api.renderMarkdown ──────── invoke("render_markdown") ───▶  markdown::render
                     ◀──────── sanitized HTML ──────────────
  api.getTheme ────────────── invoke("get_theme") ─────────▶  themes::load
  api.listThemes ──────────── invoke("list_themes") ───────▶  themes::list
  api.systemAppearance ────── invoke("system_appearance") ─▶  chrome::system_appearance
  api.searchWorkspace ─────── invoke("search_workspace") ──▶  search::search
  api.gitStatus ───────────── invoke("git_status") ────────▶  git::status (runs `git`)
  api.editorConfig ────────── invoke("editor_config") ─────▶  authorize → editorconfig::for_file
  api.getChangelog ────────── invoke("get_changelog") ─────▶  update::releases (via curl)
  api.markChangelogSeen ───── invoke("mark_changelog_seen")▶  AppState session marker
  api.writeRecovery ───────── invoke("write_recovery",       recovery::write
                               bytes, kayet-backups) ─────▶
  api.*Dialog ─────────────── invoke(...) ─────────────────▶  tauri-plugin-dialog (native pickers)
  api.exportPdf ───────────── invoke("export_pdf") ────────▶  export::pdf (NSPrintOperation)
            …                                                   …

  listen("menu")              ◀──── menu item id ───────────  on_menu_event (main.rs)
  listen("fs://changed")      ◀──── { paths } ──────────────  FsWatcher (workspace.rs)
  listen("theme://changed")   ◀──── "dark" | "light" ───────  WindowEvent::ThemeChanged
  listen("file://dropped")    ◀──── { path } ───────────────  WindowEvent::DragDrop
  listen("open://requested")  ◀──── { file, folder } ───────  RunEvent::Opened (Finder / CLI)
  listen("update://checked")  ◀──── found / up to date ─────  update.rs
  listen("update://failed")   ◀──── { error, page } ────────  update.rs
  listen("update://installed")◀──── version ────────────────  update.rs
  listen("notice")            ◀──── message ────────────────  commands.rs, update.rs
```

Native menu items are routed by id: Open Recent and Clear Recent are handled in Rust
(the backend owns that list); every other id is forwarded as a `menu` event and
dispatched by `run(id)` in `main.ts`, the same function the command palette uses.

## Security model

The web view can only reach the file system through backend commands, and every path-taking
command goes through `AppState::authorize`:

```
                     path from the frontend
                              │
                              ▼
                     canonical(path)  (resolve symlinks, ..)
                              │
             ┌────────────────┴────────────────┐
             ▼                                 ▼
   inside the workspace?             in the `allowed` set?
             │                                 │
             └──────── either ───────┬─────────┘
                                     │
                     yes ◀───────────┴───────────▶ no
                      │                            │
                      ▼                            ▼
              run the operation          Err("access denied: …")
```

The `allowed` set holds files the user picked explicitly: open / save dialogs, drag and drop,
Finder / the `kayet` command, Open Recent and the files restored from the last session. When a
file is allowed, its directory is also added to the asset protocol scope, so the preview can
show images next to it; so is `~/.kayet/cache/images/` (downloaded web images). On top of that:

- Rendered Markdown is sanitized by `ammonia` before it reaches the DOM.
- The CSP (`tauri.conf.json`) allows scripts only from the app itself, no frames, no objects,
  and network access only to the IPC endpoint.
- Updates are installed only if the downloaded app is signed by the same Developer ID team as
  the running one.

## Backend

### Startup

```
  main()
    │
    ├─ chrome::enable_spell_checking()
    ├─ config::load_from(~/.kayet/config.toml)        (missing / invalid → defaults)
    ├─ workspace::resolve(config.workspace.path)      (gone → ~/.kayet/workspace + notice)
    │
    └─ tauri::Builder
         ├─ .plugin(tauri_plugin_dialog)
         ├─ .manage(AppState { config, workspace, watcher, allowed, notice, opened })
         ├─ .menu(menu::build)
         ├─ .setup(|app| {
         │      save_config · start_watcher · refresh_recent_menu
         │      update::start_background_checks        (release builds, after 10s, daily)
         │      allow asset dirs of restored files
         │      restore window geometry · hide traffic lights
         │      show window at alpha 0 (a hidden web view doesn't render)
         │      (made opaque when the frontend calls show_window after init's first paint;
         │       made opaque anyway after 3s as a fallback)
         │  })
         ├─ .on_window_event(…)   geometry, theme, drag & drop, save config on destroy
         ├─ .invoke_handler(…)    all commands in commands.rs
         └─ .run(…)               RunEvent::Opened → AppState::open_paths
```

Files and folders opened from Finder or the `kayet` command before the frontend is ready are
held in an `OpenQueue` and picked up by the frontend with `take_opened`; later ones are emitted
as `open://requested`.

### Shared state

`AppState` (in `commands.rs`) is the only shared state, each field behind its own `Mutex`:

| Field       | Contents                                                          |
|-------------|-------------------------------------------------------------------|
| `config`    | the loaded `Config`, written back to `config.toml` on change      |
| `workspace` | canonical workspace root                                          |
| `watcher`   | `FsWatcher` on the workspace (restarted when the workspace moves) |
| `allowed`   | files the user picked outside the workspace                       |
| `notice`    | one-time message for the frontend (e.g. workspace fallback)       |
| `opened`    | queue of Finder / CLI open requests                               |

### Module dependencies

Arrows point from a module to the modules it uses; lower layers never call upward
(`update.rs` only reaches back for `AppState`). `main.rs` also uses `config`, `workspace`,
`menu` and `chrome` directly during startup.

```
  entry        main.rs ─────────────────────────────┐
                  │                                 │
                  ▼                                 ▼
  API          commands.rs  ◀────────────────  update.rs
                  │                          (AppState, dialogs)
                  │
                  ├──────────┬───────────┬───────────┬──────────┬─────────┐
                  ▼          ▼           ▼           ▼          ▼         ▼
  features     search.rs  markdown.rs  export.rs  recovery.rs  menu.rs  cli.rs
                  │                                 │           │       chrome.rs
                  │                                 │           │       default_app.rs
                  │                                 │           │       editorconfig.rs
                  │                                 │           │       git.rs
                  ▼                                 │           │
  storage      workspace.rs                         │           │
                  │                                 │           │
                  ▼                                 │           │
               config.rs  ◀─────────────────────────┴───────────┘
                  │                                 │
                  ▼                                 │
  base         fs_ops.rs  ◀─────────────────────────┘
```

### File watching

`workspace::FsWatcher` wraps `notify` (FSEvents) on the workspace root and coalesces bursts of
events (100ms) into one `fs://changed { paths }` event. The frontend refreshes the tree and, if
the open document is among the paths, compares it with the disk and shows the
"File changed on disk" banner when both sides changed.

Each tree refresh also reloads the git status (`git_status`): `git.rs` finds the repository by
walking up to a `.git`, runs `git --no-optional-locks status --porcelain -z --ignored` limited
to the workspace on a blocking thread, and returns statuses by absolute path, folders holding
changes included (`paths`), plus untracked / ignored folders whose contents share their status
(`trees`) and the checked-out branch (from `--branch`, shown in the tree header). The tree renders first and re-renders when the status arrives (only if it changed);
requests made while one runs are coalesced into one more. As `--no-optional-locks` never
rewrites `.git/index`, reading the status doesn't wake the watcher again.

## Frontend

### Structure

`main.ts` is the controller: it holds the tabs, the active document, config and session, wires
the components together through callbacks and handles every command id. The other modules are
self-contained components that know nothing about each other.

```
                                  main.ts
      (tabs, active doc, config, session, autosave, recovery, disk-change banner, run(id))
     ┌─────────┬──────────┬──────────┬─────────┬──────────┬──────────┬──────────┐
     ▼         ▼          ▼          ▼         ▼          ▼          ▼          ▼
  Editor    Preview   FileTree    Palette   Chrome     export.ts  stats.ts  bench.ts
 editor.ts preview.ts  tree.ts  palette.ts chrome.ts
     │         │
     │         ├─▶ highlight.ts  (highlight.js, loaded lazily)
     │         └── Presentation  presentation.ts (one Preview per slide shown)
     ├─▶ markdown.ts   (smart Markdown editing)
     ├─▶ languages.ts  (code grammars, loaded lazily)
     ├─▶ indent.ts     (indentation, .editorconfig save rules)
     ├─▶ folding.ts    (folding by indentation)
     ├─▶ wrapindent.ts (hanging indent of wrapped lines)
     ├─▶ find.ts       (find / replace bar)
     ├─▶ Changelog     changelog.ts (What's New overlay)
     ├─▶ About         about.ts (About panel)
     ├─▶ Settings      settings.ts (Settings panel; edits cfg through main.ts, which applies + saves)
     └─▶ dialog.ts     in-app dialogs (updates.ts asks through it too)

                  all of them call the backend only through api.ts
```

### DOM

The page is a fixed skeleton from `ui/index.html`; components render into it:

```
┌─ #titlebar (hover-revealed; tabs, doc title, stats, buttons) ─────────────────┐
├──────────────┬─┬──────────────────────────────────┬─┬─────────────────────────┤
│ #sidebar     │ │ #editor-pane                     │ │ #preview-pane           │
│   #tree      │d│   #banner (file changed on disk) │d│   #preview              │
│              │i│   #editor (CodeMirror)           │i│   (.markdown-body)      │
│  FileTree    │v│                                  │v│                         │
│              │ │   Editor                         │ │   Preview               │
├──────────────┴─┴──────────────────────────────────┴─┴─────────────────────────┤
│ #presentation (presentation mode, over everything but the title bar)          │
│ #changelog (What's New overlay, over everything)                              │
│ #about / #settings (panels) · .sheet-scrim (dialogs, added while open)        │
│ #edge-handle · #toast · #print (PDF export only)                              │
└───────────────────────────────────────────────────────────────────────────────┘
```

### Tabs and documents

Each tab keeps its path, the text last read from / written to disk and a CodeMirror state
snapshot. Only the active tab has a live `EditorView`; switching tabs swaps states into the
single editor. A document is dirty when its text differs from the saved snapshot.

Documents over ~10MB (`LARGE_DOC`) switch to **large file mode**: no preview, highlighting,
smart Markdown editing or word count, and crash recovery backups wait for a pause in typing.

### Startup

```
  init()
    ├─ getConfig · getWorkspace · configFile       apply theme, editor settings, modes
    ├─ listen(menu, fs://changed, theme://changed, notice,
    │         file://dropped, open://requested, update://checked,
    │         update://failed, update://installed)
    ├─ onCloseRequested → confirm unsaved changes → clear recovery backup
    ├─ takeOpened()                                Finder / CLI folder → workspace
    ├─ tree.setRoot(workspace)
    ├─ loadRecovery()  ── backups? ──▶ offer restore (dialog.ts confirmRestore)
    │        └─ none / declined ──▶ openSession() (open files from config.session)
    │                               then the file from Finder / CLI, if any
    ├─ takeNotice()                                one-time toast
    └─ checkChangelogOnStartup()                   What's New once after an upgrade
```

## Key flows

### Editing and saving

```
  keystroke
     │
     ▼
  CodeMirror transaction ──▶ Editor onChange callback (main.ts)
                                   │
        ┌──────────────┬───────────┼──────────────────┬───────────────────┐
        ▼              ▼           ▼                  ▼                   ▼
   update title   preview.update  scheduleStats   scheduleAutosave    scheduleBackup
   "— edited"     (150ms debounce) (word count)   (1s, if enabled)    (1s; large: on pause)
                       │                               │                   │
                       ▼                               ▼                   ▼
               render_markdown                    write_file         write_recovery
               (Rust, sanitized HTML)             (atomic rename)    (~/.kayet/recovery/)
                                                       │
                                                       ▼
                                          saved → syncBackup() removes the backup
                                          once no tab has unsaved changes
```

Before writing, `writeDoc` applies the `.editorconfig` save rules (trim trailing whitespace,
insert a final newline) to the buffer as an undoable edit, so the editor and the file agree;
autosave leaves the whitespace on the cursor lines alone. Each tab keeps its `.editorconfig`
rules (`Tab.format`), read when its file is opened or saved under a new name, and re-read for
every tab when a `.editorconfig` file is saved in kayet.

`fs_ops::write_atomic` writes to a hidden temp file next to the target and renames it into
place, so the file on disk is never half-written; permissions of an existing file are kept.

### Markdown preview

```
  editor text ──(150ms debounce)──▶ invoke("render_markdown", { text, base })
                                              │
                                              ▼
                              pulldown-cmark (GFM tables, tasks, footnotes …)
                              + <span data-line="N"> anchor per top-level block
                              + relative links / images → absolute paths
                                              │
                                              ▼
                                      ammonia sanitizer
                              + relative raw HTML <img src> → absolute paths
                                              │
                                              ▼
                        preview.ts: innerHTML, image src → asset:// URLs,
                        web images → invoke("cache_image") → local copy,
                        lazy highlight.js for code blocks, measure anchors
                        for editor ↔ preview scroll sync
```

A sequence number drops results of renders overtaken by newer ones.

The preview is offered for `.md` / `.markdown` files and for untitled documents written in
Markdown: while an untitled tab isn't known to be Markdown yet, `onChange` schedules a check
(300ms) of its text with `looksLikeMarkdown` (`markdown.ts`); a match sets the tab's `markdown`
flag, which shows the preview icon while the tab has no path (`loadDoc` resets it).

Web images are downloaded by `image_cache.rs` through the system's `curl` (http / https only,
20MB max, 30s timeout) into `~/.kayet/cache/images/<FNV-1a hash of the URL>.<ext>`, the
extension taken from the content type (or the URL); anything that isn't an image is discarded.
`images.ts` remembers each URL's download for the session, so re-renders while typing reuse it
without a round trip, and forgets failures after a minute so they are retried.

### Export

```
  File → Export as HTML… / PDF…
     │
     ▼
  invoke("render_export")  (no line anchors, relative links kept as written)
     │
     ├─ web images → their downloaded copies (cache_image), as local images
     │
     ├─ HTML: images inlined as data: URIs (read_image) + markdown-body.css
     │        → one self-contained .html → write_file
     │
     └─ PDF:  document placed into #print (print stylesheet hides everything else)
              → invoke("export_pdf") → NSPrintOperation on the WKWebView → .pdf
```

### Crash recovery

While any tab has unsaved changes, the frontend keeps `~/.kayet/recovery/buffer.json` up to date
with all dirty buffers. It is removed when everything is saved or discarded and on a clean close.
A backup present at launch therefore means kayet did not exit cleanly, and it is offered for
restoring before the session is opened.

### Opening from the terminal / Finder

```
  $ kayet notes.md              Finder: Open With → kayet
        │                                 │
        ▼                                 │
  core/cli/kayet (sh):                    │
  absolute paths, touch missing files     │
  open -b com.github.pwittchen.kayet …    │
        │                                 │
        └──────────────┬──────────────────┘
                       ▼
          RunEvent::Opened { urls }  (main.rs)
                       │
                       ▼
          AppState::open_paths: allow paths, first file + last folder
                       │
          frontend ready? ── no ──▶ OpenQueue ──▶ take_opened() in init()
                       │
                      yes
                       ▼
          emit("open://requested") ──▶ openRequested() in main.ts
```

### App updates

```
  update::start_background_checks (release builds only; 10s after launch, then every 24h)
  or "Check for Updates…"
     │
     ▼
  curl api.github.com/…/releases/latest ── newer than running version? ── no ──▶ done
     │ yes
     ▼
  emit("update://checked") → frontend dialog: Update / Skip This Version / Later
     │ Update → invoke("answer_update")
     ▼
  curl kayet-macos-<arch>.dmg → hdiutil attach → codesign: same Developer ID team?
     → ditto into place, swap the app bundle
     │
     ▼
  emit("update://installed") → frontend asks about unsaved changes → restart_app
  (install failed → emit("update://failed") → frontend offers the release page)
```

No HTTP client is compiled in; network and disk work goes through the system's `curl`,
`hdiutil`, `codesign` and `ditto`.

What's New reuses the same fetch path: `get_changelog` curls the releases list
(`update::releases`, drafts and prereleases filtered out) and the frontend renders each
body through `render_markdown`. At startup the frontend compares
`session.last_seen_version` with the running version (`changelogStartupAction`): first
run only records it, an upgrade shows the changelog once (scrolled to the new
version) and records it first (so a failed fetch never nags), and
`mark_changelog_seen` persists the marker through `AppState`, which `set_config`
preserves like `skipped_version`.

## Persistent data

```
~/.kayet/
├── config.toml          [workspace] [ui] [editor] [window] [updates] [session]
│                        — settings, window geometry, open / recent files, skipped version,
│                          last version the changelog was shown for;
│                          edited from the Settings panel (⌘,: set_config on every change)
│                          or as a normal document (Edit as Text File), reloaded on save
│                          and, after edits made elsewhere, on window focus
├── themes/              themes (<name>.toml), selected via [ui] theme
├── workspace/           default workspace (used when none is configured or it is gone)
├── cache/
│   └── images/          web images shown in the preview / exports, downloaded once
└── recovery/
    └── buffer.json      unsaved buffers, present only while there are unsaved changes
                         (or after a crash)
```

## Performance

Performance targets come from SPEC §13 and are checked by `scripts/bench.mjs` against a release
build. The design choices that serve them:

- one binary with the frontend embedded, no framework, minimal dependencies;
- heavy frontend code loaded lazily (code grammars, highlight.js);
- Markdown rendered in Rust, debounced, with stale renders dropped;
- file text and backups sent over IPC as raw bytes rather than JSON strings;
- large file mode for documents over ~10MB.

```
  scripts/bench.mjs ── launches target/release/kayet with KAYET_BENCH=<dir>, throwaway HOME
          │
          ▼
  ui/bench.ts: measures first paint, opening / typing in a large file, preview render
          │
          ▼
  invoke("bench_report") ── Rust prints the report to stdout and quits ──▶ bench.mjs
                                                                           PASS / FAIL
```

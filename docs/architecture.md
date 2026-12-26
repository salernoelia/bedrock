# Architecture

## Principles

- **Files are the truth.** Only your content is written into a folder. The index, settings and sync state live in the app's data directory and can be rebuilt.
- **Rust owns the logic.** The webview renders and forwards input.
- **Never lose data.** Atomic writes, merge before overwrite, conflict copies, a guard on mass deletion.

## Layout

```
crates/core    folders, index, links, properties, search, merge, templates
crates/dav     WebDAV and CalDAV client
crates/sync    file sync
crates/cal     tasks, events, contacts
crates/native  Swift and Kotlin glue
src-tauri      shell, adapts the crates to IPC
src            Svelte UI, CodeMirror extensions in src/editor
e2e            browser tests against the in-memory backend, src/dev/mock.ts
website        landing page
```

## One source for each thing

| Concern | Source |
|---|---|
| IPC types | Rust, generated into `src/lib/bindings.ts` |
| Markdown meaning: links, tags, headings, properties | `core::extract` |
| Commands and default shortcuts | `src/commands.ts` |
| Views | `src/views/registry.ts` |
| Colors, sizes, radii | `src/lib/tokens.css` |

The editor's grammar only decorates. A test checks that it agrees with `core::extract`.

## Saving

The editor sends its text to Rust shortly after typing stops. Rust writes it to a temporary file and renames it over the note. Bytes outside an edit never change. If the file changed on disk meanwhile, the two are merged; if they cannot be, the other version is kept as a conflict copy.

A property edit replaces only the lines of its key, so order, comments and unknown keys survive.

## Sync

Plain WebDAV, no relay server. ETags detect changes and guard uploads. Each path is decided from three states: the last agreed one, local and remote.

- Text changed on both sides is merged, otherwise both versions are kept.
- A failed listing aborts the run and is never read as deletion.
- Deleting more than 20 files or a tenth of a side waits for confirmation.

On desktop, a folder already synced by the Nextcloud client is left to it.

## Excalidraw

Drawings from the Obsidian plugin are edited in place: only the scene and the text and link sections are rewritten. An unchanged drawing is never saved. The plugin is AGPL, so this follows its file format, not its code.

## Rules

- No `unsafe`, `unwrap` or `expect` outside tests. Clippy warnings fail the build.
- TypeScript is strict. No `any`, no `invoke` outside the generated bindings.
- The webview has no filesystem or network permissions.
- Comments say why. No dead code.
- `bun run check` passes before every commit. Speed budgets are in `crates/core/tests/budgets.rs`.

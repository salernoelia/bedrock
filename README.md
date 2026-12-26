# <img src="src-tauri/icons/128x128.png" width="44" align="absmiddle" alt=""> Bedrock

Markdown notes in your own folders, on desktop and phone. Obsidian-compatible, with optional sync through your own server.

![A note open in Bedrock on a computer and a phone](website/public/hero.jpg)

[bedrock.eliasalerno.ch](https://bedrock.eliasalerno.ch)

- Live preview, links, tags, properties, fast search
- Tasks, agenda and contacts over CalDAV and CardDAV
- Sync over WebDAV: Nextcloud, OpenCloud or any DAV server
- Excalidraw drawings, math, Mermaid

## Development

Built with Tauri 2, Rust and Svelte 5. Needs [Bun](https://bun.sh) and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
bun install
bun tauri dev
```

For phones, `bun tauri ios dev` or `bun tauri android dev`.

```sh
bunx playwright install chromium webkit
bun run check
```

`bun run dev` serves the interface alone in a browser, against an in-memory backend.

See [docs/architecture.md](docs/architecture.md) for the design and [website/](website/README.md) for the landing page.

## License

[MIT](LICENSE)

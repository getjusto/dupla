# Dupla

*Dupla de Justo* — a Mac and Windows app to run your business or projects by chatting with the AI assistant you already have. Create local projects offline, connect remote HTTP MCP servers, or click a link in any compatible platform to bring your store or workspace into the app, already connected as you. Then ask for what you need, and see the result beside the chat: the page before it goes live, the new prices next to the old ones, last week's sales.

- **Your assistant, your account.** Codex and Claude Code run with the session you already have in them. If one is missing, the app installs it and opens its own sign-in, and then keeps it up to date. There is no server of ours in between.
- **One project per store.** Each one has its chats, its files and its own access, so two brands never mix.
- **A browser you share.** Your store opens at the right. The assistant can use the same tabs: it looks at a page, clicks, fills in a form and shows you how it looks.
- **It asks when it matters.** The assistant reviews its own actions: what you asked for gets done, what you didn't is blocked, and choices come as questions with options. The review is a model, so it can be wrong.
- **Open to any platform — and works offline.** Create local projects by hand, connect remote HTTP MCP servers (OAuth, Bearer token, or custom headers), or join from any platform that publishes [one JSON file](docs/project-file.md) with an optional CLI or MCP server. [Justo](https://getjusto.com) is the first integrated platform.
- **The assistant uses your computer.** In automatic mode, it can reach your files, your programs, and the internet.
- **Programs stay closed.** The program of a platform only reaches the internet and the folder of its project.

Dupla is made by Justo and works without a Justo account.

## Install it

Download the latest version from [dupla.getjusto.com](https://dupla.getjusto.com) or [GitHub releases](https://github.com/getjusto/dupla/releases/latest), for Mac (Apple Silicon, macOS 13 or later) or Windows 11 (64-bit, Intel or AMD). It keeps itself up to date.

The Windows installer and app are digitally signed by "Justo SpA". Because the app is new, Windows may still show "Windows protected your PC" at first, until enough people have installed it: choose "More info", and continue with "Run anyway" only if the publisher says "Justo SpA". If it says something else or "Unknown publisher", don't open it and download it again from [dupla.getjusto.com](https://dupla.getjusto.com). Future versions install themselves from the app, without this notice. Some Windows 11 PCs have Smart App Control on, which can block a program with no button to continue; we haven't tried Dupla there and don't recommend turning it off. If Windows blocks Dupla, tell us at https://github.com/getjusto/dupla/issues.

## Try the code

You need macOS 13 or later, [Node](https://nodejs.org) 22.18 or later, [Yarn 1](https://classic.yarnpkg.com) and [Rust](https://rustup.rs) (the version in `rust-toolchain.toml` installs itself).

```sh
yarn install
yarn demo   # two made-up stores, at http://127.0.0.1:4747
yarn dev    # in another terminal
```

While you develop, macOS doesn't open the links in the app. Get one and paste it in the first screen:

```sh
curl -s -o /dev/null -w '%{redirect_url}' http://127.0.0.1:4747/open/miga
```

## How it is organized

| Folder | What it has |
| --- | --- |
| `src` | The interface, in React |
| `src-tauri` | The window, in Tauri |
| `crates/core` | Everything else: projects and their programs, assistants and the tools of the browser. It knows nothing about the window |
| `packages/project-kit` | Types, JSON Schema and a check for whoever publishes a project file |
| `site` | The page to download it, [dupla.getjusto.com](https://dupla.getjusto.com) |
| `examples/demo-store` | A complete platform with its program, in about 400 lines |

- [The project file](docs/project-file.md): connect your platform.
- [Architecture](docs/architecture.md): how a message travels, and what protects the person.
- [AI providers](docs/ai-providers.md): what OpenAI and Anthropic allow, and how the app follows it.
- [Releasing](docs/releasing.md): signing and publishing a version.

## License

[Apache 2.0](LICENSE). The name and logo of Justo aren't part of it. The chat and the browser tools come from [T3 Code](https://github.com/pingdotgg/t3code), and part of the browser from Playwright: see [THIRD_PARTY.md](THIRD_PARTY.md). Dupla is not an official T3 Code product, and T3 Tools doesn't make or endorse it. Codex, ChatGPT, Claude and Claude Code belong to their owners, who don't make or endorse Dupla.

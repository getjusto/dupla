# Releasing

Every published copy of Dupla looks for `latest.json` in the last release of this repository when it opens and every 30 minutes. If its version is newer, it downloads it, checks its signature and changes to it when the person leaves the app, or when they choose «Reiniciar para actualizar» (`src-tauri/src/updates.rs`).

## What it needs

| Variable | What it is |
| --- | --- |
| `APPLE_SIGNING_IDENTITY` | `Developer ID Application: …`. Always the same one: with another, macOS asks again for every permission |
| `APPLE_API_ISSUER`, `APPLE_API_KEY`, `APPLE_API_KEY_PATH` | A key of App Store Connect from the same team, to notarize. Without it macOS blocks the app on other computers. [Tauri's guide](https://v2.tauri.app/distribute/sign/macos/) explains how to get both |
| `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | The key that signs the updates, or the path to it, and its password |

The public half of the last one is in `src-tauri/tauri.release.conf.json`, inside every installed copy. **Who loses the private one can't update them anymore, and who gets it can send them any program.** Keep a copy, never in this repository.

## Each version

1. Set the version in `Cargo.toml` and `package.json`, and commit.
2. `yarn release` builds, signs and notarizes. It leaves in `target/release-files` the installer, the update and its `latest.json`.
3. Open the app from the installer and check: create a local project, add a store of the demo with its link, send a message with each assistant, answer a question, change the model in the middle of a chat, ask it to use a page.
4. Push, and `yarn release --publish notes.md` publishes it. From then on every copy updates to it.

To withdraw a version, delete its release: the previous one is the last again, and the copies that didn't change yet stay as they are. The ones that did only change to a newer version.

`yarn build` makes a copy that doesn't update itself. A fork that publishes its own needs its own key and address in `tauri.release.conf.json`, and its own `FEEDBACK_URL` in `crates/core/src/identity.rs`.

## Pending

- Confirm with OpenAI and Anthropic what [AI providers](ai-providers.md) marks in bold.
- In Justo, show «Abrir en Dupla» to everyone and link the download (`DesktopApp.tsx`). Today only Justo's team sees it.
- Macs with Intel: today it is only built for Apple Silicon.
- Node (`programs.rs`) has a fixed version: raise it with each release.

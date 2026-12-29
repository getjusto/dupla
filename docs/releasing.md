# Releasing

Every published copy of Dupla looks for `latest.json` in the last release of this repository when it opens and every 30 minutes. If its version is newer, it downloads it, checks its signature and changes to it when the person leaves the app, or when they choose «Reiniciar para actualizar» (`src-tauri/src/updates.rs`).

## What it needs

A Mac builds both versions. For the one of Windows it needs `cargo install cargo-xwin`, `rustup target add x86_64-pc-windows-msvc` and `brew install llvm lld makensis`.

| Variable | What it is |
| --- | --- |
| `APPLE_SIGNING_IDENTITY` | `Developer ID Application: …`. Always the same one: with another, macOS asks again for every permission |
| `APPLE_API_ISSUER`, `APPLE_API_KEY`, `APPLE_API_KEY_PATH` | A key of App Store Connect from the same team, to notarize. Without it macOS blocks the app on other computers. [Tauri's guide](https://v2.tauri.app/distribute/sign/macos/) explains how to get both |
| `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | The key that signs the updates, or the path to it, and its password |
| `WINDOWS_SIGNER` | The program that signs the ones for Windows: [Windows](#windows) |

The public half of the key of the updates is in `src-tauri/tauri.release.conf.json`, inside every installed copy. **Who loses the private one can't update them anymore, and who gets it can send them any program.** Keep a copy, never in this repository.

## Each version

1. Set the version in `Cargo.toml` and `package.json`, and commit.
2. `yarn release` builds both, signs their programs and their updates, and notarizes the one of the Mac. It leaves in `target/release-files` the installer of each system, the update of the Mac and `latest.json`. In Windows the installer is also the update. The files have the same names in every version: the page to download links to them.
3. Open the app from the installer, in a Mac and in Windows, and check: create a local project, add a store of the demo with its link, send a message with each assistant, answer a question, change the model in the middle of a chat, ask it to use a page.
4. Push, and `yarn release --publish notes.md` publishes both. From then on every copy updates to it.

To withdraw a version, delete its release: the previous one is the last again, and the copies that didn't change yet stay as they are. The ones that did only change to a newer version.

`yarn build` makes a copy that doesn't update itself. A fork that publishes its own needs its own key and address in `tauri.release.conf.json`.

## The page to download it

`site` is [dupla.getjusto.com](https://dupla.getjusto.com). It has no build: `.github/workflows/site.yml` publishes it in GitHub Pages when it changes in `main`. Its buttons open `/mac/` and `/windows/`, which start the download and say how to install it. Both can be shared as they are.

They link to `releases/latest/download/` and the name of the file, and GitHub answers with the one of the last release. So a new version doesn't touch the page, and a release without `Dupla.dmg` or `Dupla-setup.exe` leaves a button without its file. The domain is a CNAME to `getjusto.github.io` in Route 53, and is set in the settings of Pages of the repository, not in a file.

## Windows

Its programs are signed with the certificate of Justo SpA: the app, `dupla-launcher.exe`, the uninstaller and the installer. While it builds them, Tauri runs `scripts/sign-windows.ts` with each one, and only then signs the installer as an update: the signature of Windows changes the file. `TAURI_SIGNING_PRIVATE_KEY` is another one, that only the app looks at.

The certificate is in a service of Justo, and `WINDOWS_SIGNER` is the program that asks it for a signature: its `justo-sign`, or one that runs it with an account that can approve releases. Each version uses four signatures. The script calls it with a file, first to approve it (`--approve`) and then to get it signed (`--out`). A fork needs its own certificate, and its own command in `bundle.windows.signCommand` of `tauri.release.conf.json`.

- The service doesn't take libraries, so `dupla_pipes.dll` and the ones that the installer uses go without a signature.
- Windows still shows «Windows protegió su PC» to whoever downloads the installer, now with «Justo SpA» as its publisher, until enough people install it: [Microsoft explains it](https://learn.microsoft.com/windows/apps/package-and-deploy/smartscreen-reputation). Signing every version with the same certificate keeps what the previous ones earned. The updates don't show it: the app downloads them, not a browser.
- Smart App Control looks at every program and library, and has no button to go on. Dupla wasn't tried with it: it can stop `dupla_pipes.dll`, and with it the programs of the projects.

`yarn tauri build --runner cargo-xwin --target x86_64-pc-windows-msvc` makes only this version, without signatures or updates, with `/opt/homebrew/opt/llvm/bin` first in the `PATH`. A cache of the compiler (`sccache`) doesn't see that `--config` changed: build with `RUSTC_WRAPPER=`.

It was tried on Windows Server 2025, which has the base of Windows 11: with a person without administrator, a name with spaces and accents, screens at 100% and 150%, and light and dark. The chats were tried with the real Claude Code and Codex and a service that stands in for their models, and Claude also with a real account, from its sign-in in the app. It still needs:

- Trying the sign-in and a chat with a real account of Codex.
- Trying it on a computer with Windows 11, and with Smart App Control on.
- Signing `dupla_pipes.dll`, when the service takes libraries.

## Pending

- Confirm with OpenAI and Anthropic what [AI providers](ai-providers.md) marks in bold.
- In Justo, show «Abrir en Dupla» to everyone and link the download (`DesktopApp.tsx`). Today only Justo's team sees it.
- Macs with Intel: today it is only built for Apple Silicon.
- Node (`programs.rs`) has a fixed version: raise it with each release.

# Releasing

1. Set the version in `Cargo.toml`, `package.json` and commit.
2. Build, sign and notarize:

   ```sh
   export APPLE_SIGNING_IDENTITY="Developer ID Application: …"
   export APPLE_API_ISSUER=… APPLE_API_KEY=… APPLE_API_KEY_PATH=…
   yarn build --target universal-apple-darwin
   ```

   Without a signature macOS blocks the app on other computers. [Tauri's guide](https://v2.tauri.app/distribute/sign/macos/) explains how to get the certificate.
3. Open the app from `target/universal-apple-darwin/release/bundle/macos` and check: add a store of the demo with its link, send a message with each assistant, answer a question, change the model in the middle of a chat, ask it to use a page.
4. Publish the `.dmg`.

Before the first public version:

- Confirm with OpenAI and Anthropic what [AI providers](ai-providers.md) marks in bold.
- Publish the repository, and give the JSON Schema an `$id` that points to it.
- In Justo, publish `/projects/:websiteId` and the login codes of its API, show «Abrir en Dupla» to everyone and link the download (`DesktopApp.tsx`). Today only Justo's team sees it.
- Node (`programs.rs`) has a fixed version: raise it with each release.

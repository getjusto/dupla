# Dupla

Read `docs/architecture.md` before changing `crates/core`, and `docs/ai-providers.md` before changing how an assistant signs in or runs.

- The program of a project always runs with `program.sb`, also for the app's own commands. Its file comes from a link, so never trust a value of it: check it in `project_file.rs`.
- Assistants always run in their program's automatic mode. Only the tools without `destructiveHint` in `crates/core/prompts` and the commands of `cli.unreviewed` skip that review.
- `crates/core/page` runs inside other people's pages. `playwright-injected.js` is a copy: don't edit it.
- The person only sees `out` of a project's folder (`files.rs`), and the interface can only change what is in it (`results.rs`). What a message names is in its text, as Markdown links (`src/lib/references.ts`): don't add a list of attachments anywhere.
- Anything that stands for a file goes in a `FileHandle`: it can be dragged and has the same menu everywhere. A new place to let files go is a `useDropZone`.
- The right button only opens the app's own menus. Something new that the person can act on goes in a `ContextMenu` (`src/menus`), with the same actions as its buttons. Text fields and selected text already have theirs. A handler that takes the keyboard's leaving as the end of what is written has to look at `isForMenu`.
- Interface texts come from `src/copy.ts`, the ones of the native menu from `src-tauri/src/menu.rs`, and the ones of the dialogs and notices of the Mac from `src-tauri/src/texts.rs`. Code or text taken from another project goes in `THIRD_PARTY.md`.
- ⌘F belongs to one place at a time: something that can be searched uses `useFind` (`src/lib/finding.ts`), not `useMenuAction('find')`.
- Numbers of a table are read by columns with `src/lib/numbers.ts`, never one by one.
- `crates/core` doesn't know Tauri. The window implements `core::Host`.
- Errors that reach the interface are an `ErrorCode`; their wording is in `src/copy.ts`.
- `src/types/generated` comes from `yarn types`.
- A new Tauri command goes in `commands.rs`, `lib.rs`, `build.rs`, `capabilities/main.json` and `src/lib/app.ts`.
- The project file is in four places that must agree: `docs/project-file.md`, `packages/project-kit/project.v1.json`, `packages/project-kit/src/index.ts` and `crates/core/src/project_file.rs`.
- `yarn verify` must pass.

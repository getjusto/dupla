# Architecture

```text
 Interface (React)  ──  Window (Tauri)  ──  Core (Rust)  ──  SQLite
                                              │
                        ┌─────────────────────┼──────────────────────┐
                        │                     │                      │
                  Codex / Claude Code ──► Gateway              Projects (project_file.rs)
                  (their own programs)   127.0.0.1                   │ every hour
                        │                (the app's tools)     the platform's file
                        └──► the project's program, in its sandbox ──► the platform
```

## A project

A workspace can be created locally (offline, with optional browser URLs and notes) or added from a platform's [project file](project-file.md). For platform projects, `projects.rs` does the rest:

1. A link (`dupla://install?project=…`) or direct `https://` address opens the app (`links.rs`). `project_file.rs` reads and checks the file, and the person sees what it proposes (including any CLI program or remote MCP servers). Nothing of it runs until they accept.
2. When the file includes a `cli`, `programs.rs` downloads the app's own Node the first time, with a fixed version and hash, and installs the package with npm, without its install scripts. Each version has a folder of its own, shared by the projects that use it.
3. The program signs in, with the code of the link or in the person's browser, and says whether it is signed in. Projects without a `cli` are ready immediately.
4. Remote HTTP MCP servers (`mcp.rs`) can be declared by the project file or added by hand in project settings, with `none`, `oauth` (OAuth 2.1 + PKCE with RFC 9728/8414 discovery), `bearer`, or custom `headers` auth. Credentials live in `projects/<id>/home/mcp/<server>.json` (`0600`) and are passed to Codex and Claude Code only through environment variables.
5. When the link brings `adminCode`, the first tab that opens the admin goes to `adminSignIn` instead, with the code in `window.dupla` (`admin_sign_in` in `projects.rs`). It waits in memory: it is lost when the app closes, and the person signs in by hand.
6. `keep_fresh` reads the file again every hour and applies what changed. A new program is installed before the old one stops being used.

What the app keeps of a project is in `projects/<id>` of its data: `work` (its files), `versions` (what its files were before), `home` (the session, `{home}` in the file), `bin` (the program by its name), `program.sb` (what it can do) and `codex` (the history of its chats).

`bin` goes first in the `PATH` of the assistants and of the terminal, and the variables of the file are in both. The program in `bin` is a launcher that runs the real one closed in its project ([how](#the-program-of-a-project)), with nothing of the environment but what it needs. So it works the same for an assistant, for a script of the person's or for the app.

## The program of a project

It is chosen by whoever writes the project file, so it reads and writes only in `work` and in `home`, and reaches the internet. `crates/core/src/enclosure` does it in each system.

**In a Mac** the launcher is a script that calls `sandbox-exec` with the rules of `program.sb`.

**In Windows** the program runs in an AppContainer, where Windows runs the apps of its store. Everything starts closed: `enclosure/windows.rs` gives the container of each project its two folders, and the packages and Node to read. It asks for no administrator. The account of the person has to know the container before it starts anything: it is made with the launcher, and deleted with the project. It is a strict one (LPAC), without what Windows opens to every app of its store. The launcher is a copy of `crates/launcher` with the name of the command, which reads what to run from the `.json` beside it. Some things need help there:

- Node can't start other programs and talk to them, because of the name of its pipes. `crates/node-pipes` changes that name in the memory of Node, and nothing on the disk. It can go once Node has `libuv` 1.53.
- Node looks for where a file really is from the start of the disk, which is closed. `launcher/node/preload.cjs`, the first thing that Node loads, takes the path as it is.
- Nobody outside a container can connect to it, and it can't connect to other programs of the computer. The same file asks the launcher, which is outside, to listen or to connect in its place (`bridge.rs`). `justoadmin dev` needs it to show a page.
- A container can't be refused a name that doesn't exist yet. `.claude`, `.git` and the others that configure assistants are created empty and hidden before.

One thing of the person stays open to it: the variables they keep in Windows (`HKCU\Environment`). It needs the registry to connect to the internet, and they come with it. Windows ignores what refuses something to a container, so closing them would take changing a permission of Windows itself. What other programs keep in the registry is closed.

## Its files

Everything of a project is in the app's own data (`~/Library/Application Support/com.getjusto.dupla`, or `%LOCALAPPDATA%\com.getjusto.dupla` in Windows), so the person sees it only in the app. The assistants work in `work`:

| In `work` | What it has | Who sees it |
| --- | --- | --- |
| `out` | What the assistant makes for the person, and what the person leaves with it | The person, in «Archivos», while it is being made |
| `attachments` | What the person sends | Each file opens from the message that names it |
| `instructions.md` | The person's notes, which are edited in the settings | |
| The rest | The assistant's scripts and data | Nobody |

`files.rs` lists only `out`, and checks that it is a folder: the assistant could replace it with a link to another one. When an answer ends, `TurnDone` has the files of `out` that appeared or changed meanwhile, by comparing them with how they were when it started (`versions::changed`), and the chat shows them even if the assistant doesn't name them. Another chat of the project working at the same time can add its own.

The person can organize `out` as in Finder (`results.rs`): folders, names, moving and deleting. Nothing replaces another file, and what is deleted goes to the Trash of the Mac, from where the app can bring it back while it is open. The interface can only change what is inside `out`.

Removing a project puts `out` in the Trash, with the name of the project, and deletes the rest.

### What a file was before

`versions.rs` keeps a copy of each file of `out` when an answer starts and when it ends, in `versions`, where the assistants can't write. On the disks of Macs it is a clone, which takes no space until one of the two changes. The id of a version is when the file was written and its size, so an answer that changes nothing adds none. There are up to 30 of each file. They follow it when the person or an assistant renames or moves it.

What an answer deleted is in `TurnDone.removed`, without what the person moved or deleted meanwhile (`Core::is_own_removal`), and the chat offers to bring it back. The versions of a file that is gone stay for 30 days.

The person sees one instead of the file, compares pictures with a line between the two, and goes back to one. Going back also keeps how the file was.

### Dragging

A file is dragged from the list, the chat or the message box. The drag is the system's (`finder.rs`), because the one of the web can't leave the window: the interface stops its own `dragstart` and calls `drag_files`. When it comes back to the window it looks like any file from outside, so `lib/fileDrag.ts` remembers which ones the person carries.

`lib/dropZones.ts` has the places that take files (the message, a folder, a step of the path, «Archivos», a chat of the list). Only the innermost one under the pointer answers, and the message takes what is let go anywhere else.

| From | To the message | To a folder of «Archivos» |
| --- | --- | --- |
| Outside | It is attached | It is copied |
| `out` | It is named, without a copy | It moves |
| `attachments` | It is named, without a copy | It is copied |

### How each file is shown

`src/files/formats.ts` says what each type is. The interface shows pictures, videos, PDF, tables, Markdown and pages. The core reads Excel (`calamine`) and Word (with `textutil`, which comes with the Mac, and with `system/windows_word.rs` in Windows, which only knows `.docx`). Of the rest it shows the first page as the system draws it, which is also where the small pictures of the list come from (QuickLook, in a process of its own).

A page is shown in a frame without scripts and without the internet. It can't ask for the images and styles it uses, so `ownFiles.ts` puts the ones of the project inside it.

The first versions had these folders in the person's home. `Dupla::tidy_workspace` brings them when the app starts.

### What the person attaches

The message box works like T3 Code's. A file that is dropped, pasted or chosen is copied to `attachments` at once (`attachments.rs`), and in the text it is a chip that stands for a Markdown link: `[menu.pdf](attachments/menu.pdf)`. That text is all there is of a message: it is what the assistant reads, what a draft keeps and what is copied, so there is no list of attachments anywhere else. `src/lib/references.ts` reads and writes the links.

- A paste can be files, text or both (`readClipboard` in `src/lib/attachments.ts`): Excel adds a picture of the cells to their text, and a browser adds the address to a picture. A text of more than 32 KB becomes a file.
- Photos of an iPhone (HEIC) become JPEG, and the same file attached again is still one.
- What no message and no draft names is deleted a day later, when the app starts or a chat is deleted.
- Files come in parts from the interface, with the web's own events. Tauri's (`dragDropEnabled`) only know files with a path: a photo dragged from Photos, Mail or a page doesn't have one.

## A message, step by step

1. The person sends a message. `turns.rs` checks the assistant can run, saves the message and starts it. Nothing is saved if it can't.
2. The assistant's own program runs for this message only (`agents/codex.rs`, `agents/claude.rs`). Starting it every time means it always has a current token and the project as it is today. The conversation continues by the assistant's own id. Both use the session their program already has ([how](ai-providers.md#the-session-of-the-program)).
3. The assistant runs the project's program in its terminal, and calls the app's tools through the gateway (`gateway.rs`), a local MCP server.
4. What happens is saved as items of the chat and sent to the interface as events.

A message sent while the assistant works goes to the same run (`agents/mod.rs`, `Inbox`). One it couldn't read starts another run. If the person stopped it, or it failed, the message leaves the chat and goes back to the message box (`MessageReturned`).

### When it doesn't end

- The text that is being written is saved every 1.5 seconds. If the app ends in the middle, `turns::close_interrupted` ends the answer when it starts again.
- «Continuar» and «Intentar de nuevo» are `resume_turn`. It adds a `TurnResumed` item and never another message: what comes next belongs to the same turn. If the assistant had done something, it is told to go on; if not, it gets the message again. `turns.ts` puts the parts together.
- With the limit of the account, the error says when it renews, if the maker of the assistant says it. The other assistant can go on: it is `choose_model` and then `resume_turn`.
- While the program can't reach its maker, `Retrying` tells it. It isn't saved.

### When nobody is looking

Closing the window hides it, and the assistants go on (`src-tauri/src/closing.rs`). Leaving the app, in any way, asks first if one is working, stops them and waits for what they did to be saved. `awake.rs` keeps the Mac awake while one works by itself. `notices.rs` tells how an answer ended, or that it waits for the person, only when the window isn't in front.

Windows has no Dock to come back from: there, closing the window leaves the app, unless an assistant is working. Then it stays beside the clock (`windows/leaving.rs`).

The window has one bar at the top. In a Mac, its buttons are over the sidebar. Windows can't put its own over the app: there the window has no bar of the system (`decorations` in `tauri.windows.conf.json`), and `src/components/WindowBar.tsx` moves it and has the buttons, which also work over a dialog. Pointing at the one that maximizes doesn't show the layouts of Windows 11. `Win+Z` does. Alt alone would open a menu that isn't there and stop the window: `windows/shortcuts.rs` ignores it.

The app changes to its next version when it ends, never while it runs (`src-tauri/src/updates.rs`). Restarting it to change earlier asks the same as leaving it. [Releasing](releasing.md) says how a version gets to every copy.

«Working» there is `Turns`, and not `Core::is_running`: a terminal is running even if nothing happens in it.

## The data

Projects, chats, manual MCP server definitions and preferences are in SQLite (`store.rs`), in version 6. Credentials stay on disk, never in SQLite. An item that can't be read is left out of its chat, which opens with the rest.

- A deleted chat is only marked (`deleted_at`). It can come back for 30 days, from the settings, with its pages closed and everything else as it was. `erase_chat` deletes it for good, with what its assistant kept, and makes the copies again without it.
- `backups.rs` makes a copy each day and keeps the last five. If the database can't be read, or is empty, the last copy that works takes its place, the broken one is kept in `backups` for 30 days, and the interface tells it. Without copies the app says so and changes nothing.

## Automatic review

Actions run in the automatic mode of each assistant's program, always, as in T3 Code's "auto": there is no setting for it.

- **Codex** runs with `approvalPolicy: on-request` and `approvalsReviewer: auto_review`. Another run of the model reviews every tool that isn't read-only and every command that asks to leave the sandbox, which the project's program needs.
- **Claude Code** runs with `--permission-mode auto`, which does the same with a classifier of its own.

## What the assistants can use

The whole Mac and the internet, as in T3 Code: the folder of the project is only where they work.

- **Codex** keeps its own sandbox (`filesystem` in `codex.rs`): commands read any file, use the network and write in the workspace and the temporary folders. Anything else, such as writing in other folders or using what the sandbox closes (`sips` with an SVG), asks to leave it, and the review answers. No path is denied: with one, Codex never lets a command out, and the project's program can't start inside its sandbox. In Windows its sandbox also closes secure connections (`SEC_E_NO_CREDENTIALS`) and the project's program can't start in it: such commands ask to leave it, and the launcher says why it couldn't start.
- **Claude Code** has no sandbox: its review looks at each action. It can't read the app's own data (`OWN_DATA` in `claude.rs`), but a command could. `CLAUDE_CODE_SUBPROCESS_ENV_SCRUB` would hide its credentials from the commands, but it turns the automatic mode off.
- Both search and read the web. Codex only offers its search with OpenAI's service: with another provider it uses commands or the browser.
- What the person has for other work stays out: settings, connectors and skills.
- macOS asks the person the first time one opens the Desktop, Documents, Downloads, another disk or another app. The texts are in `src-tauri/Info.plist`.

The review can allow an action, block it, or leave it to the person. A blocked one doesn't run: the assistant is told why and the chat shows it. What is left to the person becomes an `Approval` item. Questions with options (`request_user_input`, `AskUserQuestion`) become a `Question` item. `turns.rs` keeps who waits for each one.

Two things skip it: the app's own tools, except the ones that act on a page, and the commands that begin like an entry of `cli.unreviewed` in the project file. Codex gets those as rules (`write_rules` in `codex.rs`) and Claude Code as `--allowedTools`. Both look at each command of a line on its own, so `example products list && rm -rf .` is reviewed. The platform decides that list, only for its own program.

**It is a model judging a model: it can be wrong.** The app has no second lock behind it.

## The gateway

A local MCP server with the app's own tools (`app_tools.rs`): showing something to the person and using the browser beside the chat. Tables, comparisons and reports are read in the chat (`chat/ShownData.tsx`, with the components of `panel`), and open beside it only if the person asks. A file opens there by itself (`applyToPanels`). Each run of an assistant has a random token, valid while it runs and only for its chat.

`turns.rs` tells the commands of the project's program from the rest, to name the platform in the chat, and loads the site again after one that changed something.

## The browser

The tabs at the right belong to a chat. The person and the assistant use the same ones, as in T3 Code: the `preview_*` tools have T3's names and descriptions (`prompts/browser_tools.json`).

- `browser_tools.rs` checks each call and waits for pages, dialogs and downloads. It only knows the trait `browser::Browser`.
- `src-tauri/src/browser` implements it with a WebKit view per tab, or a WebView2 one in Windows (`browser/windows`), which is driven with the protocol of Chrome's developer tools. WebKit has no remote control protocol, so the actions are events made in the page (`page/automation.js`), in a world the page can't see. `page/playwright-injected.js` finds elements and describes the page the way Playwright does: it is `playwright-core` 1.64.1's own script, extracted without changes from its bundle. WebView2 draws nothing of a page that is hidden, so a picture of one would never come: `browser/windows/sight.rs` shows it out of the window while someone takes a picture or records it.
- Each workspace has its own cookies (`profile_identifier`), deleted with it. Before macOS 14 they last while the tab is open.

Known limits: the inside of frames from other sites can't be read or used, a page that only accepts real clicks (`isTrusted`) ignores the assistant's, and a window opened by a page is another tab that can't talk back to it.

What a page downloads goes to `out/Descargas` (`browser/downloads.rs`), once it is complete and with the mark of macOS for what comes from the internet. Tauri only tells the address of what ended, so there is one of each address at a time, and up to three of each tab.

The tabs of the last time come back when their chat is on the screen, but each page only loads when the person looks at it: until then it is in `sleeping` of `lib/panelStore.ts` and the assistant doesn't know it.

## Instructions

As in T3 Code, the app adds its instructions as separate sections (`instructions.rs`): the assistant's rules, the browser, what it runs in, the workspace, the project's program, the guides and the person's notes. Codex gets them as `additionalContext` with each message, in parts of up to 4,000 bytes because it silently cuts longer ones. Claude Code gets them as `--append-system-prompt`.

The pictures of a message go with it: Codex takes their path, and Claude Code their content, made smaller when it is needed (`pictures.rs`).

When the person changes the assistant of a chat, or the provider of Codex, the new one has no conversation: its first message carries what was said (`earlier_conversation` in `turns.rs`).

## What protects the person

| Risk | Protection |
| --- | --- |
| The assistant changes other files | Codex's sandbox and the automatic review of both. Reading them isn't limited, except by the questions of macOS |
| It sends data out | Only the review, and Codex's doesn't look at the network of commands that stay in its sandbox. A page or a file with hidden instructions could try it: the assistant is told that what it reads is data. The interface doesn't load remote images |
| It changes the store by mistake | The automatic review, with the limits above |
| It shows files of the person as if they were its own | «Archivos» and the messages only open what is in `work`, without following links out of it |
| It loses or spoils what was good | Every file of `out` has its versions, out of its reach |
| It leaves something for the terminal to run | The chats can't write what configures other assistants (`.agents`, `.claude`, `.codex`, `.git`) at the top of the folder, where the terminal opens, and neither can the project's program. Codex can write it in the folders inside |
| It uses the person's sessions on a page | Acting on a page is always reviewed. Snapshots hide passwords and card data |
| A page attacks the app | Each page is another webview, and the app's commands are allowed only to the interface (`src-tauri/capabilities/main.json`). Pages can't use the camera or the microphone |
| A file written by the assistant runs something | HTML is shown, printed and saved as PDF without scripts, and nothing it names on the internet is loaded. Only documents open with other apps |
| A page downloads something harmful | It is only a file in `out/Descargas`, with the mark that makes the Mac ask before running it |
| Credentials leak | The session of a project is in the private folder of its program, which only the person's account can open. Claude Code's file tools can't read it; commands of either assistant could. The app never sees any: it asks each program who is signed in |
| A link installs something harmful | It only proposes: the person sees the domain and the program, and accepts. The program runs closed in its project: it can't read the person's files, the Keychain or other projects, or open other apps. Its command and variables can't take the place of others in the terminal |
| A project file changes later | The same checks and the same sandbox. What the person trusts is the address |

The original Claude Code in the terminal is the program as Anthropic publishes it, with the person's own settings, started in automatic mode. The project's program is in its sandbox, as everywhere.

**The sandbox isn't perfect.** `sandbox-exec` is the one Codex uses too, and Apple calls it deprecated without giving another for this. It stops mistakes and simple attacks, so accept only links of platforms you know.

## The interface

The chat (messages, questions, approvals and message box) started from T3 Code's, with its colors and classes written again over this app's own components. The gray canvas with white cards is the one of Justo's admin, and the model picker is this app's own. `THIRD_PARTY.md` has the licenses.

The pages are native views above the interface, so nothing can be drawn over them. While a dialog is open, `panel/Page.tsx` puts a picture of the page in its place and then hides it. Whatever goes over a page has to use `panel/coverBrowser.ts`.

They also take the keyboard. The shortcuts belong to the native menu (`src-tauri/src/native_menu.rs`), or to each view in Windows (`windows/shortcuts.rs`), and work from anywhere: `menu.rs` sends the action to the interface, and `useMenuAction` in `lib/menu.ts` hears it. Don't listen for ⌘ and a letter in a component: the ones of the menu never arrive as keys.

⌘F has several possible answers on the same screen: the chat, the files, a table and the page. `useFind` (`lib/finding.ts`) gives it to the one the person used last. A bar to search goes beside a page, never over it.

The Edit menu acts where the cursor is, and `useEditMenu` (`files/useFileKeys.ts`) shows how a list gets ⌘A and ⌘C from it.

### Long chats

Only the last turns are drawn, and the earlier ones as the person goes up. `toTurns` answers the same object for a turn that didn't change, so an answer that is being written only draws itself. Whatever a turn receives in `Timeline.tsx` has to stay the same too.

`lib/jump.ts` takes the person to a message from the search. It works on the items, and not on what is drawn.

### Paper, PDF and Excel

`print/documents.tsx` makes a page complete by itself of what is on the screen: with all the rows of a table, the images inside and a policy that closes the internet. `src-tauri/src/printing.rs` loads it in a view nobody sees, to print it or to save it in «Archivos». A page of the browser prints itself.

`lib/numbers.ts` reads the numbers of a table by columns, because `12.500` alone can be two things. Sorting uses it, and so does what is saved for Excel (`documents::workbook`), where numbers have to be numbers.

### The right button

Everything in the window answers the right button with a menu of the interface, and never with WebKit's, which belongs to a browser: its «Reload» would load the whole app again.

`menus/ContextMenu.tsx` goes around what has the menu. The innermost one with something to offer answers, and with `isPart` it also shows the actions of what is around it: a cell, then its answer, then the chat. The one of `App.tsx` answers for the rest of the window. Two things have the same actions everywhere, and come first: a text field (`FieldItems`, with the corrections of the Mac) and a text that was selected (`SelectedTextItems`).

WebKit does things that `menus/place.ts` undoes: it selects the word under the pointer, it forgets what is selected when the menu takes the keyboard, and a field takes the opening of its menu as the person leaving it.

Where the interface hears nothing, inside a page of the browser or in a frame, WebKit does try to open its menu. `src-tauri/src/right_click.rs` cancels it and says where it was. For a page, `page/place.js` reads what is under the pointer, in the world that the page can't see, and `panel/Page.tsx` opens the menu over a picture of the page. A page with a menu of its own keeps it. Cancelling takes more than leaving the menu empty: AppKit would wait for the next click and keep it.

Pasting and correcting are done by the Mac (`editing.rs`), because the interface can't read the clipboard or the dictionaries. The inside of a PDF keeps the menu of the system, with its zoom and pages.

| Folder of `src` | What it has |
| --- | --- |
| `sidebar` | The projects and the list of chats. `chatGroups.ts` has its order: what waits for the person, the pinned ones, the rest by date |
| `search` | The box of ⌘K. What was said in the chats is searched in the core (`search.rs`) |
| `chat` | The conversation. `turns.ts` orders its items and `workGroups.ts` puts together the repeated steps |
| `panel` | The tabs at the right: the browser, the files and what opens there. The tables and charts are also the ones of the chat |
| `menus` | The menus of the right button |
| `print` | What is printed or saved as PDF |
| `files` | «Archivos», which goes through the folders of `out`, and how each file is seen |
| `projects`, `settings` | Adding a project and what can be set |

What the person leaves (widths, pinned chats, drafts, recent pages, frequent requests, the last chat of each project and what was open beside it) is kept as preferences of the app, not in the browser storage of the window.

## Types

`crates/core/src/model.rs` defines what the interface sees. After changing it run `yarn types`.

## Developing

Debug builds read these variables. Release builds ignore them.

| Variable | For |
| --- | --- |
| `DUPLA_DATA_DIR` | Another folder for the app's data, with the database and the projects |
| `DUPLA_ANTHROPIC_API_URL` | A fake model for Claude Code. For Codex, `openai_base_url` in its configuration |

To try the app as another person, without programs or sessions, open it with another `HOME`.

In a debug build ⌥⌘I opens the inspector of the interface: the right button doesn't have it.

`yarn verify` type-checks and lints everything.

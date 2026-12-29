# AI providers

Dupla doesn't sell, share or pay for AI. Each person uses their own account, on their own computer, with the program its maker publishes. This page says how each one connects and which rules its maker has. Last reviewed: December 24, 2026.

It is how the project reads public documents, not legal advice.

## The session of the program

Each assistant uses the session its own program already has, in the folder it uses by default: `~/.codex` and `~/.claude`. The app has no API keys of its own. A program that the person configured with a key, or with another service, keeps using it.

An assistant whose program has a session that works is active, and the person does nothing. The others have one button, **Activar**, which does what is missing (`agents/setup.rs`) and says it before starting. The app never sees a session: each step is the program's own, as in T3 Code.

1. **The program.** If it isn't installed or it is too old, the maker's installer runs in the background, without questions. It may add its folder to the person's shell profile.
2. **The session.** The app asks the program who is signed in, the same way the chat runs it. If there is a session that works, it ends here.
3. **The authorization.** Otherwise it starts the program's own sign-in and opens its page in the person's browser. Codex gives the page through its app server (`account/login/start`). Claude Code runs `claude auth login`, with a script as `$BROWSER` that keeps the page it wanted to open. Then it asks the program again: what it says is the only thing that counts.

A sign-in from the app is the person's own: it also changes the account of the program outside the app. An active assistant offers it too («Usar otra cuenta»), because a service can refuse a session its program believes good.

## Another folder

Someone can have more than one folder for the same program: one for each account, or one that connects through a proxy. In «Avanzado», in the settings, they choose which one each assistant uses (`agents/folder.rs`). It is what `CODEX_HOME` and `CLAUDE_CONFIG_DIR` do in the terminal, and it only changes this app.

- The list has the folders in the person's home that start with `.codex` or `.claude` and have a configuration, with the service each one connects to. The path of any other can be written.
- Everything follows the folder: the session, the service, the sign-in from the app and the models. A chat whose model isn't in the new service goes on with the default one.
- It counts from the next message. A Codex conversation goes on if the provider is the same. A Claude Code conversation is in the folder where it started, so the chat goes on in a new one that starts with what was said. The original interface can't do that: it goes on with the folder where it started.
- The app keeps where each conversation is (`native_connection`), so deleting a chat deletes it there too.
- With the default folder, `CLAUDE_CONFIG_DIR` must not exist: with it, Claude Code looks for the session of another folder, even if the path is the same.

The program is the same for all the folders.

## Updates

While the app is open, every 30 minutes it asks the makers for the last version of the installed programs, at the addresses their own updaters use (`agents/install.rs`), and compares it with the one on the computer. The request says nothing about the person.

The app runs the maker's installer by itself (`Setups::keep_updated`) only when all of this is true, as T3 Code does with its automatic updates on:

- **The installer put the program there.** It keeps each version in its own folder, so a chat that is working stays on the one it started with. A copy from npm, Homebrew or a launcher of the person's own isn't touched.
- **The version has been out for a day.** A maker withdraws a broken one in its first hours. A program that is too old to answer doesn't wait.
- **No chat is working.**
- **The person left updates on** in the program, in its default folder and in the one the app uses: `check_for_update_on_startup` in Codex, `DISABLE_AUTOUPDATER` and `DISABLE_UPDATES` in the `env` of Claude Code's settings. Whoever chose Claude Code's stable channel stays on it.

An update that fails leaves the version there was, and the app tries again a day later. «Actualizar», in the settings, runs the same installer at once and says what went wrong. With a copy from npm or Homebrew, it adds the maker's own, which the app uses from then on.

Raising the `oldest` version of a program above Claude Code's stable channel leaves the people of that channel without the assistant until the channel catches up.

## Codex (OpenAI)

- Codex runs with a home of its own for each project (`ProjectDir::codex_home`) where `auth.json` is a link to the one in the person's folder. Codex follows it when it renews the session, so both keep working. A copy would end one of them, because each renewal works once. Windows asks for an administrator to make a link: without one there are two files, and `agents/codex_session_windows.rs` keeps them the same under Codex's own lock.
- **Only the connection is shared** (`agents/codex_account.rs`): the session and the provider of its configuration. The person's instructions, tools, rules and history for other work stay out. The provider's settings are copied to a file only the person can read.
- **A chat doesn't mix providers.** When Codex's provider changes, it goes on in a new conversation that starts with what was said (`Connection::provider`).
- A session that Codex keeps in the Keychain can't be shared, because it belongs to one folder. Signing in from the app keeps it in a file.

This is app-server's own authentication. [OpenAI allows it](https://learn.chatgpt.com/docs/app-server#auth-endpoints) in local or open source applications that already use it, recommends moving to Sign in with ChatGPT, and says it "has never been permitted for commercial or hosted services". Whether an app maintained by a company with a commercial platform qualifies is OpenAI's decision: **confirm it with them before distributing the app to customers** ([contact form](https://openai.com/form/sign-in-with-chatgpt-interest/)). If they say no, the way they offer is [Sign in with ChatGPT for open source apps](https://developers.openai.com/siwc/token-sharing-open-source).

The app uses the experimental part of app-server's protocol for the sections of instructions and the questions with options. An update of Codex can change it, and the app installs updates: try each new version of Codex with the app in its first day.

## Claude Code (Anthropic)

- Claude Code keeps its session in the Keychain, for its own folder only, so it runs with the person's folder. In the chat, options leave out what they have there for other work (`agents/claude.rs`): settings, hooks, instructions, skills, agents and MCP servers (`--restricted`, `--strict-mcp-config`), and the connectors of their claude.ai account (`ENABLE_CLAUDEAI_MCP_SERVERS`).
- Those options also leave out where Claude Code connects, so the app passes it (`CONNECTION_VARIABLES`) and hides it from the commands of the chat: the address, token, key and headers of Anthropic's variables in the `env` of the person's `settings.json`. Other ways to connect, such as `apiKeyHelper`, Bedrock or Vertex, only work in the terminal.
- Its conversations are in the person's own history, as with T3 Code. Deleting a chat deletes its conversation.
- The automatic mode makes extra requests to review actions, with the same account.
- It can also open in a terminal inside the app: the original interface, with the person's own settings.

[Anthropic's rules](https://code.claude.com/docs/en/legal-and-compliance) say two things that matter here:

- A product can run Claude Code if the program isn't modified, its sign-in methods stay available and each person uses and pays for their own account. The app does that.
- Developers of products "should use API key authentication", and may not "route requests through Free, Pro, Max, or Ultra plan credentials on behalf of their users".

The chat runs Claude Code with the person's subscription, as T3 Code does. **It is a decision of the project, for people who run it on their own computer, and Anthropic hasn't approved it: ask them before distributing the app to customers** ([contact](https://www.anthropic.com/contact-sales)). If they say no, the chat needs an API key and the subscription stays only in the terminal.

Running Claude Code in a product also requires accepting Anthropic's Commercial Terms.

## Names and logos

The interface names the assistants in plain text and marks them with initials. The makers' logos need their written permission.

## Adding another assistant

Write a module in `crates/core/src/agents` that runs a `Turn` and reports `AgentEvent`s, and add it to `Engine` in `turns.rs` and to `setup.rs`. It must accept MCP servers over HTTP, review its own actions, and take a list of commands that skip its review. Views and the browser come from the gateway.

Before adding it, read its terms and write here how the app follows them. It needs an automatic mode of its own: the app doesn't review actions.

# The project file

Any platform where people manage something (stores, sites, clients) can join Dupla with one JSON file and one link — or people can paste the file's `https://` address directly. A project file can connect a command line program (`cli`), remote HTTP MCP servers (`mcp`), browser pages (`admin`, `site`), instructions and guides, or any combination of them.

Version 1. The [JSON Schema](../packages/project-kit/project.v1.json) is normative.

## In five minutes

1. Answer a file like this at an `https` address of its own for each project:

   ```json
   {
     "protocol": 1,
     "name": "Café Lunar",
     "logo": "https://example.com/logos/cafe-lunar.png",
     "admin": "https://example.com/cafe-lunar/admin",
     "adminSignIn": "https://example.com/dupla",
     "site": "https://cafelunar.example",
     "provider": {"name": "Example", "url": "https://example.com"},
     "cli": {
       "package": "@example/cli@1.4.0",
       "command": "example",
       "env": {"EXAMPLE_HOME": "{home}"},
       "login": ["auth", "login", "--store", "cafe-lunar"],
       "loginCode": "EXAMPLE_LOGIN_CODE",
       "status": ["auth", "status"],
       "logout": ["auth", "logout"],
       "unreviewed": [["auth", "status"], ["products", "list"]]
     },
     "instructions": "Run `example --help` to see what you can do."
   }
   ```

2. Check it: `yarn check-project https://example.com/projects/cafe-lunar`
3. Put the link in your site:

   ```text
   dupla://install?project=https%3A%2F%2Fexample.com%2Fprojects%2Fcafe-lunar&code=ONE_TIME_CODE
   ```

[`examples/demo-store`](../examples/demo-store) is a complete platform to copy from, with its program.

The file is public: put in it what your site already shows. The access comes from the sign-in.

## What the app does with it

| When | What happens |
| --- | --- |
| The person opens the link | The app reads the file and shows the name, the logo, the domain and the program. Nothing runs until they accept |
| They accept | It installs `package`, runs `login` and then `status` |
| Every hour, and when the app starts | It reads the file again. A new name, logo, instructions or version of the program applies by itself. The app sends the `ETag` you answered: a `304` is enough |
| The access ends | `status` says so, and the person gets a button that runs `login` again |
| They remove the project | It runs `logout` and deletes what the program saved |

If the file can't be read, the app goes on with the last one.

## The fields

| Field | What it is |
| --- | --- |
| `protocol` | `1` |
| `name` | The project's name, up to 80 characters |
| `logo` | Optional. PNG, JPEG, WebP or SVG, up to 5 MB. A square one looks best |
| `admin` | Optional. Where people manage it in your platform. The app opens it beside the chat, as the first page. The access of your program isn't shared with it: the person signs in there, or `adminSignIn` does |
| `adminSignIn` | Optional. The page that signs the person in to `admin` with the `adminCode` of the link, [below](#signing-in-to-the-admin) |
| `site` | Optional. Its public site, the next page beside the chat |
| `provider` | Your platform: `name`, and optionally the `url` of your site |
| `cli` | Optional. Your command line program, below |
| `mcp` | Optional. Up to 16 remote HTTP MCP servers, below |
| `instructions` | Optional. Markdown that tells the assistant how to use your project, up to 32 KB |
| `guides` | Optional. Up to 30 Markdown files of up to 64 KB for longer tasks: `id`, `title`, `description` and `url`, on the same origin as the file. The assistant sees each `description` and reads the guide when the task calls for it |
| `starters` | Optional. Up to four ideas for an empty chat: `title` and `prompt` |

Addresses are `https`. The app doesn't follow redirects.

### `cli`

| Field | What it is |
| --- | --- |
| `package` | An npm package with its exact version (`@example/cli@1.4.0`), or the address of an npm `.tgz` on the same origin as the file |
| `command` | The program of that package, by its name in `bin`. It can't be the name of a program of macOS |
| `env` | Variables that every command gets. Their names start like the command (`example` → `EXAMPLE_…`). `{home}` is a private folder that belongs to this project: keep the session there |
| `login` | The arguments that sign in |
| `loginCode` | Optional. The variable where `login` gets the code of the link |
| `status` | The arguments that tell whether it is signed in |
| `logout` | Optional. The arguments that end the access, also on your side |
| `unreviewed` | Optional. Beginnings of commands that run without a review, below |

The program runs with the app's own copy of [Node](https://nodejs.org) (26), so the person doesn't need to have it. Install scripts of npm packages don't run.

### `mcp`

Optional list of up to 16 remote Streamable HTTP MCP servers exposed for the project. People can also add remote HTTP MCP servers by hand in project settings (even in local/offline projects).

| Field | What it is |
| --- | --- |
| `id` | Plain identifier (`a-z`, `0-9`, `-`, `_`, `.`), unique within the project. Cannot be `dupla` |
| `name` | Optional display name, up to 80 characters. Defaults to `id` |
| `url` | Streamable HTTP MCP endpoint (`https://...`) |
| `auth` | Optional: `none` (default), `oauth` (MCP OAuth 2.1 + PKCE with RFC 9728 / RFC 8414 discovery and Dynamic Client Registration), `bearer` (person supplies a Bearer token), or `headers` (person supplies custom HTTP headers) |
| `clientId` | Optional static OAuth client ID for servers without Dynamic Client Registration |
| `scopes` | Optional OAuth scopes override |
| `unreviewed` | Optional list of tool names that run without the assistant's automatic review |

Credentials are never stored in the project file or SQLite: each server's tokens or headers live in a private `0600` file inside the project's folder and are passed to Codex and Claude Code only through environment variables.

## Signing in

**With a code.** The best link signs the person in by itself. They already have a session in your site, so create a code there for that person and that project and add it to the link as `code`. The app gives it to `login` in the variable that `loginCode` names. Make it impossible to guess, valid for one use and for a few minutes: 15 is enough to install the program the first time.

**With the browser.** Without a code, or when it doesn't work anymore, `login` runs without that variable. If the person has to approve something in their browser, print the address: the app opens the first `https` address that the command prints, and waits until the command ends. A program can wait for the answer on `127.0.0.1`.

`login` ends with code 0 when it signed in. `status` prints one JSON object:

```json
{"loggedIn": true, "account": "ana@example.com"}
```

`account` is optional. If it can't know, for example without internet, it ends with another code and the app changes nothing.

### Signing in to the admin

The browser beside the chat has its own cookies in each project, so the person isn't signed in there. Their click in your site can do it for them:

1. Create another code for their session in your site, and add it to the link as `adminCode`. Make it like `code`: impossible to guess, for one use and a few minutes.
2. The first time the app opens `admin` after that link, it goes to `adminSignIn` instead. That page finds the code in `window.dupla`:

   ```js
   const {code, next} = window.dupla ?? {}
   ```

3. Change the code for a session, and go to `next`, which is `admin`. If the code doesn't work, go there too: your admin asks the person to sign in. If someone is already signed in, keep them.

The code only comes in `window.dupla`. Don't accept it in the address: any link could then sign a person in, in any browser, to an account that isn't theirs. The app opens links that others make too, so show in your admin who is signed in.

The assistant shares that browser, so it can do in your admin what the person can.

## Reviews

The assistant reviews its own commands before running them. One that begins like an entry of `unreviewed` runs at once: `["products", "list"]` covers `example products list --all`. List only what can't change anything that people see, whatever its other arguments say. Everything else is reviewed: it runs if the person asked for it, or is blocked.

The review is a model, so it can be wrong. Keep your own permissions and limits.

## What your program can touch

Your program always runs closed in the project, also when it signs in:

- It reads and writes the folder of the project and `{home}`. It can't read the rest of the person's files, their Keychain or what other projects saved.
- It uses the internet, and can listen on `127.0.0.1`.
- It can't open other apps. To open a page, print its address.

The app can't check what a program does with the person's account in your platform. That is why the person sees your domain before accepting.

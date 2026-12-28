/** The project file, version 1. `docs/project-file.md` explains each field. */
export interface ProjectFile {
  $schema?: string
  protocol: 1
  /** Up to 80 characters. */
  name: string
  /** PNG, JPEG, WebP or SVG. */
  logo?: string
  /** Where people manage the project in your platform. */
  admin?: string
  /** The page that signs the person in to `admin` with the `adminCode` of the link. */
  adminSignIn?: string
  /** The project's public site. */
  site?: string
  provider: {name: string; url?: string}
  cli?: Cli
  /** Remote HTTP MCP servers exposed for this project. */
  mcp?: McpServerSpec[]
  /** Markdown that tells the assistant how to use the project. */
  instructions?: string
  guides?: Guide[]
  /** Up to four ideas for an empty chat. */
  starters?: {title: string; prompt: string}[]
}

export interface Cli {
  /** `name@1.2.3` of npm, or the address of a `.tgz` on the origin of the file. */
  package: string
  /** The program of the package, by its name in `bin`. */
  command: string
  /** Names start like the command. `{home}` is a private folder for this project. */
  env?: Record<string, string>
  login: string[]
  /** The variable where `login` gets the code of the link. */
  loginCode?: string
  /** Prints a `Status`. */
  status: string[]
  logout?: string[]
  /** Beginnings of commands that run without the assistant's review. */
  unreviewed?: string[][]
}

export type McpAuthKind = 'none' | 'oauth' | 'bearer' | 'headers'

export interface McpServerSpec {
  /** Plain identifier (cannot be `dupla`). */
  id: string
  /** Display name shown to the person. Defaults to `id`. */
  name?: string
  /** Streamable HTTP MCP endpoint (`https://...`). */
  url: string
  /** Defaults to `none`. */
  auth?: McpAuthKind
  /** Optional static OAuth client ID if the server doesn't support Dynamic Client Registration. */
  clientId?: string
  scopes?: string[]
  /** Tool names that run without the assistant's automatic review. */
  unreviewed?: string[]
}

export interface Guide {
  id: string
  title: string
  /** Tells the assistant when to read it. */
  description: string
  /** A Markdown file on the origin of the project file. */
  url: string
}

/** What the `status` command prints, as JSON. */
export interface Status {
  loggedIn: boolean
  account?: string
}

/** What the page at `adminSignIn` finds in `window.dupla`. */
export interface AdminSignIn {
  /** The `adminCode` of the link. */
  code: string
  /** The address of `admin`, to go on to. */
  next: string
}

/**
 * The link that opens the app to add a project. `code` signs in the program once, without the
 * browser, and `adminCode` signs in the person to the admin.
 */
export function installLink(project: string | URL, code?: string, adminCode?: string): string {
  const link = new URL('dupla://install')
  link.searchParams.set('project', String(project))
  if (code) link.searchParams.set('code', code)
  if (adminCode) link.searchParams.set('adminCode', adminCode)
  return link.href
}

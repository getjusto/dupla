/**
 * Builds the version of `Cargo.toml` for Mac and for Windows, from a Mac, and leaves in
 * `target/release-files` what its release needs. With `--publish` it publishes that release: every
 * copy of the app updates to it.
 *
 * `docs/releasing.md` has what it needs to run.
 */
import {execFileSync} from 'node:child_process'
import {copyFileSync, mkdirSync, readFileSync, rmSync, writeFileSync} from 'node:fs'
import {join} from 'node:path'

const REPOSITORY = 'getjusto/dupla'
const REQUIRED = [
  'APPLE_SIGNING_IDENTITY',
  'APPLE_API_ISSUER',
  'APPLE_API_KEY',
  'APPLE_API_KEY_PATH',
  'TAURI_SIGNING_PRIVATE_KEY',
  'TAURI_SIGNING_PRIVATE_KEY_PASSWORD',
  'WINDOWS_SIGNER',
]
const WINDOWS_TARGET = 'x86_64-pc-windows-msvc'

function run(program: string, ...args: string[]) {
  execFileSync(program, args, {stdio: 'inherit'})
}

function read(program: string, ...args: string[]): string {
  return execFileSync(program, args, {encoding: 'utf8'}).trim()
}

function fail(reason: string): never {
  console.error(reason)
  process.exit(1)
}

function versionOf(file: string, pattern: RegExp): string {
  return pattern.exec(readFileSync(file, 'utf8'))?.[1] ?? fail(`${file} has no version`)
}

const version = versionOf('Cargo.toml', /^version = "(.+)"$/m)
const tag = `v${version}`
const folder = join('target/release-files', tag)
// Without the version: `site` links to the file of the last release by its name.
const macInstaller = 'Dupla.dmg'
const macUpdate = 'Dupla.app.tar.gz'
/** A copy in Windows updates by running the installer of the next version. */
const windowsInstaller = 'Dupla-setup.exe'

/** What `latest.json` says of each system. */
interface PublishedUpdate {
  url: string
  signature: string
}

function build() {
  const missing = REQUIRED.filter(name => process.env[name] === undefined)
  if (missing.length) fail(`Missing in the environment: ${missing.join(', ')}`)

  // A cache of the compiler doesn't see that `--config` changed: it can answer with a copy that never
  // looks for updates.
  process.env.RUSTC_WRAPPER = ''
  rmSync(folder, {recursive: true, force: true})
  mkdirSync(folder, {recursive: true})
  // First the one that takes a few minutes: Apple can take half an hour to notarize the other.
  const windows = buildForWindows()
  const mac = buildForMac()

  // Installed copies read it from the last release, by these names. Without it they don't update.
  const latest = {
    version,
    pub_date: new Date().toISOString(),
    platforms: {'darwin-aarch64': mac, 'windows-x86_64': windows},
  }
  writeFileSync(join(folder, 'latest.json'), `${JSON.stringify(latest, null, 2)}\n`)
  console.log(`\n${folder} is ready. Try it, and publish it with: yarn release --publish notes.md`)
}

/** `scripts/sign-windows.ts` signs its programs, and then Tauri the installer as an update. */
function buildForWindows(): PublishedUpdate {
  // Homebrew leaves this compiler out of the PATH. Only this build uses it, not the one of the Mac.
  const compiler = join(read('brew', '--prefix', '--installed', 'llvm'), 'bin')
  const path = process.env.PATH
  process.env.PATH = `${compiler}:${path}`
  tauriBuild('--runner', 'cargo-xwin', '--target', WINDOWS_TARGET)
  process.env.PATH = path

  const built = `Dupla_${version}_x64-setup.exe`
  return takeUpdate(join('target', WINDOWS_TARGET, 'release/bundle/nsis', built), windowsInstaller)
}

function buildForMac(): PublishedUpdate {
  tauriBuild()
  const bundles = 'target/release/bundle'
  const path = join(folder, macInstaller)
  copyFileSync(join(bundles, 'dmg', `Dupla_${version}_aarch64.dmg`), path)

  // Tauri notarizes the app, but not its installer.
  const {APPLE_API_ISSUER = '', APPLE_API_KEY = '', APPLE_API_KEY_PATH = ''} = process.env
  const credentials = ['--issuer', APPLE_API_ISSUER, '--key-id', APPLE_API_KEY]
  const key = ['--key', APPLE_API_KEY_PATH]
  run('xcrun', 'notarytool', 'submit', path, '--wait', '--timeout', '30m', ...credentials, ...key)
  run('xcrun', 'stapler', 'staple', path)

  // The Mac has to open both without a warning.
  run('spctl', '-a', '-t', 'exec', '-vv', join(bundles, 'macos/Dupla.app'))
  run('spctl', '-a', '-t', 'open', '--context', 'context:primary-signature', '-vv', path)

  return takeUpdate(join(bundles, 'macos/Dupla.app.tar.gz'), macUpdate)
}

function tauriBuild(...options: string[]) {
  run('yarn', 'tauri', 'build', '--config', 'src-tauri/tauri.release.conf.json', ...options)
}

/** Copies what a system downloads to update. Its signature is beside it: Tauri left it there. */
function takeUpdate(built: string, name: string): PublishedUpdate {
  copyFileSync(built, join(folder, name))
  return {
    url: `https://github.com/${REPOSITORY}/releases/download/${tag}/${name}`,
    signature: readFileSync(`${built}.sig`, 'utf8').trim(),
  }
}

function publish(notes: string) {
  if (read('git', 'status', '--porcelain')) fail('There are changes without a commit')
  const commit = read('git', 'rev-parse', 'HEAD')
  if (commit !== read('git', 'rev-parse', '@{upstream}')) fail('The last commit is not pushed')
  const names = [macInstaller, macUpdate, windowsInstaller, 'latest.json']
  const files = names.map(name => join(folder, name))
  const release = ['--repo', REPOSITORY, '--target', commit, '--title', `Dupla ${tag}`]
  run('gh', 'release', 'create', tag, ...files, ...release, '--notes-file', notes)
}

if (versionOf('package.json', /"version": "(.+)"/) !== version) {
  fail('Cargo.toml and package.json have different versions')
}
const [option, notes] = process.argv.slice(2)
if (option === undefined) build()
else if (option === '--publish' && notes) publish(notes)
else fail('Usage: yarn release [--publish notes.md]')

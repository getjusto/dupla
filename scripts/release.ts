/**
 * Builds, signs and notarizes the version of `Cargo.toml`, and leaves in `target/release-files` what
 * its release needs. With `--publish` it publishes that release: every copy of the app updates to it.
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
]
/** The only processor it is built for. */
const ARCHITECTURE = 'aarch64'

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
const installer = `Dupla_${version}_${ARCHITECTURE}.dmg`
const update = `Dupla_${version}_${ARCHITECTURE}.app.tar.gz`

/** Installed copies read `latest.json` from the last release. Without it they don't update. */
function build() {
  const missing = REQUIRED.filter(name => process.env[name] === undefined)
  if (missing.length) fail(`Missing in the environment: ${missing.join(', ')}`)

  run('yarn', 'tauri', 'build', '--config', 'src-tauri/tauri.release.conf.json')
  const bundles = 'target/release/bundle'
  rmSync(folder, {recursive: true, force: true})
  mkdirSync(folder, {recursive: true})
  copyFileSync(join(bundles, 'dmg', installer), join(folder, installer))
  copyFileSync(join(bundles, 'macos/Dupla.app.tar.gz'), join(folder, update))

  // Tauri notarizes the app, but not its installer.
  const {APPLE_API_ISSUER = '', APPLE_API_KEY = '', APPLE_API_KEY_PATH = ''} = process.env
  const credentials = ['--issuer', APPLE_API_ISSUER, '--key-id', APPLE_API_KEY]
  const key = ['--key', APPLE_API_KEY_PATH]
  const path = join(folder, installer)
  run('xcrun', 'notarytool', 'submit', path, '--wait', '--timeout', '30m', ...credentials, ...key)
  run('xcrun', 'stapler', 'staple', path)

  // The Mac has to open both without a warning.
  run('spctl', '-a', '-t', 'exec', '-vv', join(bundles, 'macos/Dupla.app'))
  run('spctl', '-a', '-t', 'open', '--context', 'context:primary-signature', '-vv', path)

  const latest = {
    version,
    pub_date: new Date().toISOString(),
    platforms: {
      [`darwin-${ARCHITECTURE}`]: {
        url: `https://github.com/${REPOSITORY}/releases/download/${tag}/${update}`,
        signature: readFileSync(join(bundles, 'macos/Dupla.app.tar.gz.sig'), 'utf8').trim(),
      },
    },
  }
  writeFileSync(join(folder, 'latest.json'), `${JSON.stringify(latest, null, 2)}\n`)
  console.log(`\n${folder} is ready. Try it, and publish it with: yarn release --publish notes.md`)
}

function publish(notes: string) {
  if (read('git', 'status', '--porcelain')) fail('There are changes without a commit')
  const commit = read('git', 'rev-parse', 'HEAD')
  if (commit !== read('git', 'rev-parse', '@{upstream}')) fail('The last commit is not pushed')
  const files = [installer, update, 'latest.json'].map(file => join(folder, file))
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

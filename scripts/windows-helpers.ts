/**
 * Builds the two programs that go beside the app on Windows (`crates/launcher` and
 * `crates/node-pipes`) and leaves them where `tauri.windows.conf.json` takes them from. Tauri runs it
 * before building the app.
 */
import {spawnSync} from 'node:child_process'
import {copyFileSync} from 'node:fs'
import {join} from 'node:path'
import {fileURLToPath} from 'node:url'

const root = fileURLToPath(new URL('..', import.meta.url))
const target = process.env.TAURI_ENV_TARGET_TRIPLE ?? 'x86_64-pc-windows-msvc'
// From a Mac or Linux, with the libraries of Windows that `cargo-xwin` downloads.
const build = process.platform === 'win32' ? ['build'] : ['xwin', 'build']
const packages = ['-p', 'dupla-launcher', '-p', 'dupla-pipes']
// Apart from the app: they are built in another way.
const built = join(root, 'target/windows-helpers')
// So that they don't need a library of Microsoft that not every computer has. Tauri does it for the
// app.
const flags = `CARGO_TARGET_${target.toUpperCase().replaceAll('-', '_')}_RUSTFLAGS`
const {status} = spawnSync(
  'cargo',
  [...build, '--release', '--locked', '--target', target, '--target-dir', built, ...packages],
  {cwd: root, stdio: 'inherit', env: {...process.env, [flags]: '-C target-feature=+crt-static'}},
)
if (status !== 0) process.exit(status ?? 1)

for (const file of ['dupla-launcher.exe', 'dupla_pipes.dll']) {
  copyFileSync(join(built, target, 'release', file), join(built, file))
}

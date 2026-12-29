/**
 * Signs a program for Windows in its place, with Justo's certificate. While `yarn release` builds
 * the installer, Tauri runs this with each program inside it, with its uninstaller and with the
 * installer itself.
 *
 * `WINDOWS_SIGNER` is the program that asks for the signature. `docs/releasing.md` has how.
 */
import {execFileSync} from 'node:child_process'
import {copyFileSync, mkdtempSync, readFileSync, rmSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {basename, join} from 'node:path'

/** The service has a list of projects, all with the same certificate, and Dupla isn't in it. */
const PROJECT = ['--project', 'hub']

/** A library has the header of a program, with a mark. */
function isLibrary(path: string): boolean {
  const content = readFileSync(path)
  const header = content.readUInt32LE(0x3c)
  return (content.readUInt16LE(header + 22) & 0x2000) !== 0
}

function sign(signer: string, path: string) {
  const folder = mkdtempSync(join(tmpdir(), 'dupla-sign-'))
  try {
    // NSIS gives its uninstaller without the extension that the service asks for.
    const program = join(folder, 'program.exe')
    const signed = join(folder, 'signed.exe')
    copyFileSync(path, program)
    execFileSync(signer, [program, ...PROJECT, '--approve'], {stdio: 'inherit'})
    execFileSync(signer, [program, ...PROJECT, '--out', signed], {stdio: 'inherit'})
    copyFileSync(signed, path)
  } finally {
    rmSync(folder, {recursive: true, force: true})
  }
}

const [path] = process.argv.slice(2)
const signer = process.env.WINDOWS_SIGNER
if (!path || !signer) {
  console.error('Usage: WINDOWS_SIGNER=<program> node scripts/sign-windows.ts <file>')
  process.exit(1)
}
if (isLibrary(path))
  console.log(`${basename(path)} stays unsigned: the service only takes programs`)
else sign(signer, path)

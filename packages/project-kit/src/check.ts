#!/usr/bin/env node
/**
 * Checks that a project file is ready for the app:
 *
 *   node packages/project-kit/src/check.ts https://example.com/projects/1
 *
 * It doesn't install or run the program, so it can't check what its commands do.
 */
import {readFile} from 'node:fs/promises'
import {Ajv2020} from 'ajv/dist/2020.js'
import addFormats from 'ajv-formats'
import type {ProjectFile} from './index.ts'

const problems: string[] = []

function check(passed: unknown, requirement: string) {
  console.log(`${passed ? '✓' : '✗'} ${requirement}`)
  if (!passed) problems.push(requirement)
}

/** The app doesn't follow redirects either. */
async function get(url: string, headers: Record<string, string> = {}): Promise<Response | null> {
  try {
    return await fetch(url, {headers, redirect: 'manual', signal: AbortSignal.timeout(20_000)})
  } catch {
    return null
  }
}

async function readProject(address: string): Promise<ProjectFile | null> {
  const response = await get(address)
  const file: unknown = response?.ok ? await response.json().catch(() => null) : null
  check(file, `There is a JSON file at ${address}`)
  if (!response || !file) return null

  const schema = JSON.parse(await readFile(new URL('../project.v1.json', import.meta.url), 'utf8'))
  const ajv = new Ajv2020({allErrors: true, strictTypes: false})
  addFormats.default(ajv)
  const isValid = ajv.validate(schema, file)
  check(isValid, 'The file follows the schema')
  for (const error of ajv.errors ?? []) {
    console.log(`    ${error.instancePath || '/'} ${error.message}`)
  }
  const etag = response.headers.get('etag')
  const again = etag ? await get(address, {'if-none-match': etag}) : null
  if (again?.status !== 304) {
    console.log('  Tip: answer an ETag, and 304 to who already has it: the app asks every hour.')
  }
  return isValid ? (file as ProjectFile) : null
}

async function checkProject(project: ProjectFile, address: string) {
  const {origin} = new URL(address)
  if (project.cli) {
    const {command, env = {}, loginCode} = project.cli
    const letters = (text: string) => text.replaceAll(/[^A-Za-z0-9]/g, '').toUpperCase()
    for (const name of [...Object.keys(env), ...(loginCode ? [loginCode] : [])]) {
      check(letters(name).startsWith(letters(command)), `${name} starts like ${command}`)
    }
    const isAddress = /^https?:/.test(project.cli.package)
    if (isAddress) {
      const isHere = new URL(project.cli.package).origin === origin
      check(
        isHere && (await get(project.cli.package))?.ok,
        'The package is on the origin of the file',
      )
    } else {
      const [name, version] = project.cli.package.split(/(?<=.)@/)
      const found = await get(`https://registry.npmjs.org/${name}/${version}`)
      const manifest = found?.ok ? ((await found.json()) as {bin?: Record<string, string>}) : null
      check(manifest, `${project.cli.package} is in npm`)
      if (manifest) check(manifest.bin?.[command], `The package has the program ${command}`)
    }
  }
  const seenMcp = new Set<string>()
  for (const server of project.mcp ?? []) {
    const lower = server.id.toLowerCase()
    check(lower !== 'dupla', `MCP server «${server.id}» does not use the reserved id dupla`)
    check(!seenMcp.has(lower), `MCP server «${server.id}» has a unique id`)
    seenMcp.add(lower)
  }
  if (project.logo) {
    const type = (await get(project.logo))?.headers.get('content-type') ?? ''
    check(/^image\//.test(type), 'The logo is an image')
  }
  for (const {id, url} of project.guides ?? []) {
    const isHere = new URL(url).origin === origin
    check(isHere && (await get(url))?.ok, `The guide «${id}» is on the origin of the file`)
  }
}

const address = process.argv[2]
if (!address) {
  console.error('Usage: check.ts <address of a project file>')
  process.exit(2)
}
const project = await readProject(address)
if (project) await checkProject(project, address)
console.log(problems.length ? `\n${problems.length} problems` : '\nReady for the app')
process.exit(problems.length ? 1 : 0)

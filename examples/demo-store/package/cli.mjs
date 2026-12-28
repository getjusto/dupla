#!/usr/bin/env node
/** The program of the demo platform: what an assistant uses to work with one store. */
import {randomBytes} from 'node:crypto'
import {once} from 'node:events'
import {mkdir, readFile, rm, writeFile} from 'node:fs/promises'
import {createServer} from 'node:http'
import {homedir} from 'node:os'
import {join} from 'node:path'

const HELP = `tiendademo auth login --store <id> | status | logout
tiendademo products list
tiendademo products price <id> <precio>
tiendademo sales
tiendademo home show
tiendademo home draft '<JSON con headline y text>'   deja un borrador y entrega su dirección
tiendademo home publish <id del borrador>`

const base = process.env.TIENDADEMO_API ?? 'http://127.0.0.1:4747'
const home = process.env.TIENDADEMO_HOME ?? join(homedir(), '.tiendademo')
const sessionFile = join(home, 'session.json')

async function call(path, {method = 'GET', body, token} = {}) {
  const response = await fetch(`${base}/api${path}`, {
    method,
    headers: {
      ...(token ? {authorization: `Bearer ${token}`} : {}),
      ...(body ? {'content-type': 'application/json'} : {}),
    },
    body: body && JSON.stringify(body),
  })
  const answer = await response.json()
  if (!response.ok) throw Object.assign(new Error(answer.error), {status: response.status})
  return answer
}

async function session() {
  const saved = await readFile(sessionFile, 'utf8').catch(() => null)
  return saved ? JSON.parse(saved).token : null
}

/** Without a code, the person approves in their browser and the page comes back here. */
async function codeFromBrowser(store) {
  const state = randomBytes(16).toString('hex')
  const server = createServer().listen(0, '127.0.0.1')
  await once(server, 'listening')
  const page = new URL('/authorize', base)
  const back = `http://127.0.0.1:${server.address().port}/`
  page.search = new URLSearchParams({store, state, back})
  console.log(page.href)
  try {
    for (;;) {
      const [request, response] = await once(server, 'request')
      const answer = new URL(request.url, back).searchParams
      const isMine = answer.get('state') === state
      response.end(isMine ? 'Listo. Ya puedes cerrar esta página.' : 'Este enlace no es de aquí.')
      if (isMine) return answer.get('code')
    }
  } finally {
    server.closeAllConnections()
    server.close()
  }
}

async function login([, store]) {
  const code = process.env.TIENDADEMO_LOGIN_CODE ?? (await codeFromBrowser(store))
  const {token} = await call('/session', {method: 'POST', body: {code}})
  await mkdir(home, {recursive: true, mode: 0o700})
  await writeFile(sessionFile, JSON.stringify({token}), {mode: 0o600})
  return {loggedIn: true}
}

async function status() {
  const token = await session()
  if (!token) return {loggedIn: false}
  try {
    return {loggedIn: true, ...(await call('/session', {token}))}
  } catch (error) {
    if (error.status === 401) return {loggedIn: false}
    throw error
  }
}

async function logout() {
  const token = await session()
  if (token) await call('/session', {method: 'DELETE', token})
  await rm(sessionFile, {force: true})
  return {loggedIn: false}
}

async function main([group, action, ...rest]) {
  if (group === 'auth' && action === 'login') return login(rest)
  if (group === 'auth' && action === 'status') return status()
  if (group === 'auth' && action === 'logout') return logout()
  const command = [group, action].filter(Boolean).join(' ')
  const known = {
    'products list': () => ['/products'],
    'products price': ([id, price]) => [
      `/products/${id}`,
      {method: 'PATCH', body: {price: +price}},
    ],
    sales: () => ['/sales'],
    'home show': () => ['/home'],
    'home draft': ([json]) => ['/home/drafts', {method: 'POST', body: JSON.parse(json)}],
    'home publish': ([draft]) => ['/home', {method: 'PUT', body: {draft}}],
  }[command]
  if (!known) return HELP
  const token = await session()
  if (!token) throw new Error('No hay una sesión. Conecta el proyecto de nuevo.')
  const [path, options] = known(rest)
  return call(path, {...options, token})
}

main(process.argv.slice(2)).then(
  result => console.log(typeof result === 'string' ? result : JSON.stringify(result)),
  error => {
    console.error(error.message)
    process.exitCode = 1
  },
)

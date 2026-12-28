/**
 * A platform for Dupla that needs no account. Start it with `yarn demo` and open the page
 * it prints: each store has a link that adds it to the app.
 */
import {execFileSync} from 'node:child_process'
import {createHash, randomBytes} from 'node:crypto'
import {createServer, type IncomingMessage, type ServerResponse} from 'node:http'
import {installLink, type ProjectFile} from '@dupla/project-kit'
import {findStore, priceText, type Store, stores} from './data.ts'
import {readJson, sendHtml, sendJson} from './http.ts'

const port = Number(process.env.PORT ?? 4747)
const baseUrl = `http://127.0.0.1:${port}`
const CODE_MINUTES = 15

/** The program, packed as npm does. A new version needs a new address. */
const program = execFileSync('tar', ['-czf', '-', '-C', `${import.meta.dirname}/..`, 'package'])

/** Codes that sign in once, and the sessions they opened. The same ones sign in the admin. */
const codes = new Map<string, {store: Store; expiresAt: number}>()
const sessions = new Map<string, Store>()

function newCode(store: Store): string {
  const code = randomBytes(24).toString('base64url')
  codes.set(code, {store, expiresAt: Date.now() + CODE_MINUTES * 60_000})
  return code
}

function useCode(code: unknown): Store | undefined {
  const found = codes.get(String(code))
  codes.delete(String(code))
  return found && found.expiresAt > Date.now() ? found.store : undefined
}

function projectFile(store: Store): ProjectFile {
  return {
    protocol: 1,
    name: store.name,
    logo: `${baseUrl}/logos/${store.id}.svg`,
    admin: `${baseUrl}/admin/${store.id}`,
    adminSignIn: `${baseUrl}/dupla`,
    site: `${baseUrl}/${store.id}`,
    provider: {name: 'Tiendas de demostración', url: baseUrl},
    cli: {
      package: `${baseUrl}/tiendademo-1.0.0.tgz`,
      command: 'tiendademo',
      env: {TIENDADEMO_HOME: '{home}', TIENDADEMO_API: baseUrl},
      login: ['auth', 'login', '--store', store.id],
      loginCode: 'TIENDADEMO_LOGIN_CODE',
      status: ['auth', 'status'],
      logout: ['auth', 'logout'],
      unreviewed: [
        ['auth', 'status'],
        ['products', 'list'],
        ['sales'],
        ['home', 'show'],
        ['home', 'draft'],
      ],
    },
    instructions: 'Run `tiendademo` without arguments to see its commands. It prints JSON.',
    guides: [
      {
        id: 'portada',
        title: 'Cambiar la portada',
        description: 'Read when changing the headline or the text of the home page.',
        url: `${baseUrl}/guides/portada.md`,
      },
    ],
    starters: [
      {title: 'Ver las ventas', prompt: '¿Cómo estuvieron las ventas de los últimos siete días?'},
      {title: 'Cambiar la portada', prompt: 'Propón un nuevo titular para la portada.'},
    ],
  }
}

const homePageGuide = `# Change the home page

1. Prepare the change with \`tiendademo home draft\` and open its \`url\` for the person.
2. When they like it, publish it with \`tiendademo home publish <id>\`.
`

const escaped = (value: string) => value.replace(/[&<>"]/g, c => `&#${c.charCodeAt(0)};`)

function showSite(store: Store, draftId: string | null, response: ServerResponse) {
  const {headline, text} = (draftId && store.drafts.get(draftId)) || store.home
  const products = store.products
    .map(({name, price}) => `<li>${name} <span>${priceText(price)}</span></li>`)
    .join('')
  sendHtml(
    response,
    200,
    `<p class="brand">${store.name}</p><h1>${escaped(headline)}</h1><p>${escaped(text)}</p>
     <ul>${products}</ul>`,
    `body{background:${store.color}14}h1{font-size:40px;line-height:1.1;max-width:14ch}
     .brand{color:${store.color};font-weight:600}ul{list-style:none;padding:0;width:min(320px,80vw)}
     li{display:flex;justify-content:space-between;padding:8px 0;border-top:1px solid #0001}`,
  )
}

/** What the program asks for, always about the store of its session. */
async function answerApi(path: string, request: IncomingMessage, response: ServerResponse) {
  const token = request.headers.authorization?.replace('Bearer ', '') ?? ''
  const method = `${request.method} ${path}`
  if (method === 'POST /session') {
    const {code} = ((await readJson(request)) ?? {}) as {code?: unknown}
    const store = useCode(code)
    if (!store) return sendJson(response, 401, {error: 'El código venció o ya se usó'})
    const session = randomBytes(24).toString('base64url')
    sessions.set(session, store)
    return sendJson(response, 200, {token: session})
  }
  const store = sessions.get(token)
  if (!store) return sendJson(response, 401, {error: 'La sesión terminó'})
  const [, productId] = path.match(/^\/products\/([\w-]+)$/) ?? []
  const product = store.products.find(({id}) => id === productId)
  if (request.method === 'PATCH' && product) {
    const {price} = (await readJson(request)) as {price?: unknown}
    if (!Number.isInteger(price) || Number(price) <= 0) {
      return sendJson(response, 400, {error: 'El precio tiene que ser un número entero'})
    }
    product.price = Number(price)
    return sendJson(response, 200, product)
  }
  switch (method) {
    case 'GET /session':
      return sendJson(response, 200, {account: `persona@${store.id}.example`})
    case 'DELETE /session':
      sessions.delete(token)
      return sendJson(response, 200, {})
    case 'GET /products':
      return sendJson(response, 200, {products: store.products})
    case 'GET /sales':
      return sendJson(response, 200, {currency: 'CLP', lastSevenDays: store.sales})
    case 'GET /home':
      return sendJson(response, 200, store.home)
    case 'POST /home/drafts': {
      const {headline, text} = (await readJson(request)) as Record<string, unknown>
      const id = randomBytes(12).toString('base64url')
      store.drafts.set(id, {
        headline: String(headline ?? store.home.headline),
        text: String(text ?? store.home.text),
      })
      return sendJson(response, 200, {id, url: `${baseUrl}/${store.id}?draft=${id}`})
    }
    case 'PUT /home': {
      const {draft} = (await readJson(request)) as {draft?: string}
      const page = store.drafts.get(draft ?? '')
      if (!page) return sendJson(response, 404, {error: 'Ese borrador no existe'})
      store.home = page
      return sendJson(response, 200, page)
    }
    default:
      return sendJson(response, 404, {error: 'No existe'})
  }
}

/** Signs in the browser of the app, with the code that only the app can give to this page. */
const adminSignInPage = `<h1>Entrando…</h1><script>
  const {code, next} = window.dupla ?? {}
  if (code) fetch('/dupla', {method: 'POST', body: JSON.stringify({code})})
    .finally(() => location.replace(next))
</script>`

async function signInAdmin(request: IncomingMessage, response: ServerResponse) {
  if (request.method !== 'POST') return sendHtml(response, 200, adminSignInPage)
  const {code} = ((await readJson(request)) ?? {}) as {code?: unknown}
  const store = useCode(code)
  if (!store) return sendJson(response, 401, {error: 'El código venció o ya se usó'})
  const session = randomBytes(24).toString('base64url')
  sessions.set(session, store)
  response.setHeader('set-cookie', `demo=${session}; Path=/admin; HttpOnly; SameSite=Lax`)
  sendJson(response, 200, {})
}

function showAdmin(store: Store, request: IncomingMessage, response: ServerResponse) {
  const [, session = ''] = request.headers.cookie?.match(/(?:^|; )demo=([\w-]+)/) ?? []
  const isSignedIn = sessions.get(session) === store
  const text = isSignedIn
    ? `Entraste como persona@${store.id}.example.`
    : 'Ábrela en Dupla desde el inicio de la demostración para entrar.'
  sendHtml(response, isSignedIn ? 200 : 401, `<h1>Admin de ${store.name}</h1><p>${text}</p>`)
}

/** The person approves a sign-in that began without a code. */
function authorize(url: URL, response: ServerResponse) {
  const store = findStore(url.searchParams.get('store'))
  const back = url.searchParams.get('back') ?? ''
  if (!store || !/^http:\/\/127\.0\.0\.1:\d+\/$/.test(back)) {
    return sendHtml(response, 400, '<h1>Este enlace no es válido</h1>')
  }
  const done = new URL(back)
  done.searchParams.set('state', url.searchParams.get('state') ?? '')
  done.searchParams.set('code', newCode(store))
  sendHtml(
    response,
    200,
    `<h1>Autorizar Dupla</h1><p>Podrá trabajar con ${store.name}.</p>
     <a class="action" href="${escaped(done.href)}">Autorizar</a>`,
  )
}

/** Answers a file that the app asks for every hour. */
function sendFile(request: IncomingMessage, response: ServerResponse, body: string, type: string) {
  const etag = `"${createHash('sha256').update(body).digest('hex').slice(0, 32)}"`
  const isKnown = request.headers['if-none-match'] === etag
  response.writeHead(isKnown ? 304 : 200, {etag, 'content-type': type}).end(isKnown ? '' : body)
}

async function handle(request: IncomingMessage, response: ServerResponse) {
  const url = new URL(request.url ?? '/', baseUrl)
  const [, folder = '', name = ''] = url.pathname.match(/^\/([\w.-]*)\/?([\w.-]*)$/) ?? []
  if (url.pathname.startsWith('/api/')) {
    return answerApi(url.pathname.slice('/api'.length), request, response)
  }
  if (url.pathname === '/authorize') return authorize(url, response)
  if (url.pathname === '/dupla') return signInAdmin(request, response)
  if (folder === 'tiendademo-1.0.0.tgz') {
    return response.writeHead(200, {'content-type': 'application/gzip'}).end(program)
  }
  if (folder === 'guides') return sendFile(request, response, homePageGuide, 'text/markdown')
  const store = findStore(name.replace(/\.svg$/, '') || folder)
  if (folder === 'projects' && store) {
    return sendFile(request, response, JSON.stringify(projectFile(store)), 'application/json')
  }
  if (folder === 'logos' && store) {
    const logo = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><rect width="96" height="96" fill="${store.color}"/><text x="48" y="65" text-anchor="middle" font-family="Georgia" font-size="52" fill="#fff">${store.name[0]}</text></svg>`
    return sendFile(request, response, logo, 'image/svg+xml')
  }
  if (folder === 'admin' && store) return showAdmin(store, request, response)
  if (store) return showSite(store, url.searchParams.get('draft'), response)
  if (url.pathname !== '/') return sendHtml(response, 404, '<h1>No existe</h1>')
  const links = stores.map(
    ({id, name}) => `<p><a class="action" href="/open/${id}">${name}</a></p>`,
  )
  sendHtml(response, 200, `<h1>Tiendas de demostración</h1><p>Abrir en Dupla</p>${links.join('')}`)
}

const server = createServer((request, response) => {
  // A code is made when the person clicks, so each link works.
  const store = findStore(request.url?.match(/^\/open\/(\w+)$/)?.[1])
  if (store) {
    const project = `${baseUrl}/projects/${store.id}`
    const location = installLink(project, newCode(store), newCode(store))
    return response.writeHead(302, {location}).end()
  }
  handle(request, response).catch(error => {
    console.error(error)
    if (!response.headersSent) sendJson(response, 500, {error: 'Falló la demostración'})
  })
})
server.listen(port, '127.0.0.1', () => {
  console.log(`Open ${baseUrl} and choose a store to add it to Dupla`)
})

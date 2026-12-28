import type {IncomingMessage, ServerResponse} from 'node:http'

const MAX_BODY_BYTES = 100_000

export async function readBody(request: IncomingMessage): Promise<Buffer> {
  const chunks: Buffer[] = []
  let size = 0
  for await (const chunk of request as AsyncIterable<Buffer>) {
    size += chunk.length
    if (size > MAX_BODY_BYTES) throw new Error('The body is too large')
    chunks.push(chunk)
  }
  return Buffer.concat(chunks)
}

export async function readJson(request: IncomingMessage): Promise<unknown> {
  return JSON.parse((await readBody(request)).toString() || 'null')
}

export function sendJson(response: ServerResponse, status: number, body: unknown) {
  response.writeHead(status, {'content-type': 'application/json'}).end(JSON.stringify(body))
}

const PAGE_STYLE = `body{margin:0;min-height:100vh;display:grid;place-content:center;justify-items:center;
text-align:center;font:16px/1.5 system-ui,sans-serif;color:#18181b;padding:24px}
h1{font-size:28px;letter-spacing:-.02em;margin:0 0 8px}p{margin:0 0 20px;color:#52525b}
.action{display:inline-block;padding:8px 14px;border-radius:8px;background:#18181b;color:#fff;text-decoration:none}`

export function sendHtml(response: ServerResponse, status: number, body: string, style = '') {
  response
    .writeHead(status, {'content-type': 'text/html; charset=utf-8'})
    .end(
      `<!doctype html><html lang="es"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><style>${PAGE_STYLE}${style}</style><body>${body}</body></html>`,
    )
}

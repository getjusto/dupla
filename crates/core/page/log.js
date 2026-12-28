// Runs in the page before its own code: keeps the end of what it logs and requests, for
// `preview_snapshot`. The page can see it, so nothing here is a secret.
;(() => {
  const MAX_ENTRIES = 50
  const MAX_TEXT = 2000
  const log = {console: [], network: []}
  const keep = (entries, entry) => {
    entries.push({...entry, timestamp: new Date().toISOString()})
    if (entries.length > MAX_ENTRIES) entries.shift()
  }
  const text = value => {
    try {
      if (value instanceof Error) return `${value.name}: ${value.message}`
      return typeof value === 'object' ? JSON.stringify(value) : String(value)
    } catch {
      return String(value)
    }
  }
  for (const level of ['log', 'info', 'warn', 'error']) {
    const original = console[level]
    console[level] = function (...values) {
      keep(log.console, {level, text: values.map(text).join(' ').slice(0, MAX_TEXT)})
      return original.apply(this, values)
    }
  }
  addEventListener('error', event => {
    if (event.message)
      keep(log.console, {
        level: 'error',
        text: event.message.slice(0, MAX_TEXT),
        source: event.filename,
      })
  })
  addEventListener('unhandledrejection', event => {
    keep(log.console, {
      level: 'error',
      text: `Unhandled rejection: ${text(event.reason)}`.slice(0, MAX_TEXT),
    })
  })
  // A `data:` address carries its content.
  const address = url => {
    const full = String(url)
    return full.startsWith('data:') ? 'data:' : full.slice(0, MAX_TEXT)
  }
  const originalFetch = window.fetch
  if (originalFetch) {
    window.fetch = async function (input, init) {
      const url = address(input?.url ?? input)
      const method = (init?.method ?? input?.method ?? 'GET').toUpperCase()
      try {
        const response = await originalFetch.apply(this, arguments)
        keep(log.network, {url, method, status: response.status, failed: !response.ok})
        return response
      } catch (error) {
        keep(log.network, {url, method, status: null, failed: true, errorText: text(error)})
        throw error
      }
    }
  }
  const {open, send} = XMLHttpRequest.prototype
  const requests = new WeakMap()
  XMLHttpRequest.prototype.open = function (method, url) {
    requests.set(this, {method: String(method).toUpperCase(), url: address(url)})
    return open.apply(this, arguments)
  }
  XMLHttpRequest.prototype.send = function () {
    this.addEventListener('loadend', () => {
      const failed = this.status === 0 || this.status >= 400
      keep(log.network, {...requests.get(this), status: this.status || null, failed})
    })
    return send.apply(this, arguments)
  }
  Object.defineProperty(window, '__duplaLog', {value: log})
})()

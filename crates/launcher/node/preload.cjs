// What Node loads first when it runs closed in a container of Windows (`crates/launcher`), also in
// the programs that it starts. Some things of Node don't work there by themselves.
'use strict'

const fs = require('node:fs')
const net = require('node:net')
const path = require('node:path')

// Windows changes these when it starts a container, to folders that nobody made.
for (const name of ['TEMP', 'TMP', 'LOCALAPPDATA']) process.env[name] = process.env.APPDATA

// 1. Talking to the programs it starts (`crates/node-pipes`).
require('./{pipes}')

// 2. Finding where a file really is: Node looks at each folder from the start of the disk, and the
// first ones are closed. A path that can be opened is taken as it is.
function orItself(real) {
  return function realpath(file, ...rest) {
    try {
      return real.call(this, file, ...rest)
    } catch (error) {
      if (error.code !== 'EPERM' && error.code !== 'EACCES') throw error
      fs.statSync(file)
      return path.resolve(String(file))
    }
  }
}
const realpathSync = orItself(fs.realpathSync)
realpathSync.native = orItself(fs.realpathSync.native)
const realpath = (file, options, done = options) => {
  process.nextTick(() => {
    let real
    try {
      real = realpathSync(file, typeof options === 'function' ? undefined : options)
    } catch (error) {
      return done(error)
    }
    done(null, real)
  })
}
realpath.native = realpath
fs.realpathSync = realpathSync
fs.realpath = realpath
fs.promises.realpath = async (file, options) => realpathSync(file, options)

// 3. Listening: nobody outside a container can connect to it, not even in the same computer. The
// launcher, which is outside, listens in its place and brings each connection through a pipe.
const BRIDGE = process.env.DUPLA_BRIDGE
const ADDRESS = '127.0.0.1'
const HERE = ['localhost', ADDRESS, '::1']
const EVERYWHERE = [undefined, null, '', '0.0.0.0', '::']
const listen = net.Server.prototype.listen
const address = net.Server.prototype.address
const listening = Symbol('dupla.listening')
let count = 0

/** Asks the launcher something, and waits for its answer. */
function ask(question) {
  const bridge = fs.openSync(BRIDGE, 'r+')
  try {
    fs.writeSync(bridge, `${JSON.stringify(question)}\n`)
    const answer = Buffer.alloc(1024)
    return JSON.parse(answer.toString('utf8', 0, fs.readSync(bridge, answer)))
  } finally {
    fs.closeSync(bridge)
  }
}

/** What `listen` or `connect` was called with, when it is a port. */
function portOf([first, second]) {
  const isNumber = value => /^\d+$/.test(String(value))
  if (first && typeof first === 'object') {
    const isPort = first.path === undefined && first.fd === undefined && !first._handle
    return isPort && isNumber(first.port ?? 0)
      ? {port: Number(first.port ?? 0), host: first.host}
      : null
  }
  if (first === undefined || first === null || typeof first === 'function') return {port: 0}
  if (!isNumber(first)) return null
  return {port: Number(first), host: typeof second === 'string' ? second : undefined}
}

net.Server.prototype.listen = function (...args) {
  const wanted = BRIDGE ? portOf(args) : null
  const isHere = wanted && [...HERE, ...EVERYWHERE].includes(wanted.host)
  if (!isHere) return listen.apply(this, args)
  const done = args.at(-1)
  if (typeof done === 'function') this.once('listening', done)
  const pipe = `dupla-${process.pid}-${++count}`
  const answer = ask({listen: wanted.port, pipe})
  if (answer.error) {
    const where = `${ADDRESS}:${wanted.port}`
    const error = new Error(`listen ${answer.error}: ${where}`)
    const {port} = wanted
    Object.assign(error, {code: answer.error, syscall: 'listen', address: ADDRESS, port})
    process.nextTick(() => this.emit('error', error))
    return this
  }
  this[listening] = {address: ADDRESS, family: 'IPv4', port: answer.port}
  this.prependListener('connection', socket => {
    Object.defineProperty(socket, 'remoteAddress', {value: ADDRESS, configurable: true})
  })
  this.once('close', () => {
    this[listening] = undefined
    ask({close: answer.port})
  })
  return listen.call(this, `\\\\.\\pipe\\LOCAL\\${pipe}`)
}

net.Server.prototype.address = function () {
  return this[listening] ?? address.call(this)
}

// 4. The other way: a page of this same computer, as who makes a platform has. The launcher goes
// there, and what comes after the question is the connection.
const connect = net.Socket.prototype.connect
net.Socket.prototype.connect = function (...args) {
  // Node calls itself with everything inside a list.
  const given = Array.isArray(args[0]) ? args[0] : args
  const wanted = BRIDGE && !this.encrypted ? portOf(given) : null
  if (!wanted?.port || ![...HERE, undefined, null].includes(wanted.host)) {
    return connect.apply(this, args)
  }
  const done = given.at(-1)
  connect.call(this, {path: BRIDGE}, ...(typeof done === 'function' ? [done] : []))
  this.write(`${JSON.stringify({connect: wanted.port})}\n`)
  return this
}

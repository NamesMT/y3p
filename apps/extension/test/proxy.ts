import type { AddressInfo } from 'node:net'
import { createServer, request } from 'node:http'

/** What Chrome itself asks for: the time, and news of its own. */
const OF_CHROME = /^(?:http:\/\/clients2\.google\.com\/time\/|(?:www\.google\.com|redirector\.gvt1\.com):443$)/

/** Hears of everything that leaves a browser, also from its background worker and new tabs. */
export interface Proxy {
  /** For `launch` */
  args: string[]
  /** The address of every request that Chrome did not make for itself, or the host if it was to be a secure one. */
  requests: () => string[]
  /** Lets this address through too. */
  open: (address: string) => void
  stop: () => void
}

/** `address`: what it lets through. Everything else gets an invented page. */
export async function startProxy(address?: string): Promise<Proxy> {
  const requests: string[] = []
  const open = address
    ? [address]
    : []
  const proxy = createServer((asked, response) => {
    const { url, method, headers } = asked
    requests.push(url!)
    if (!open.some(address => url!.startsWith(`${address}/`)))
      return void response.writeHead(200, { 'content-type': 'text/html' }).end('A page')
    const passed = request(url!, { method, headers }, (answer) => {
      response.writeHead(answer.statusCode!, answer.headers)
      answer.pipe(response)
    }).on('error', () => response.destroy())
    response.on('close', () => passed.destroy())
    asked.pipe(passed)
  }).on('connect', ({ url }, socket) => {
    requests.push(url!)
    socket.on('error', () => {})
    socket.end('HTTP/1.1 502 No\r\n\r\n')
  })
  await new Promise<void>(resolve => proxy.listen(0, '127.0.0.1', resolve))
  return {
    args: [
      `--proxy-server=127.0.0.1:${(proxy.address() as AddressInfo).port}`,
      // Without this, Chrome asks this device itself.
      '--proxy-bypass-list=<-loopback>',
    ],
    requests: () => requests.filter(address => !OF_CHROME.test(address)),
    open: address => void open.push(address),
    stop() {
      proxy.closeAllConnections()
      proxy.close()
    },
  }
}

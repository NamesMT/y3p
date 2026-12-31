import { createHash } from 'node:crypto'
import fs from 'node:fs'
import http from 'node:http'
import path from 'node:path'
import { serviceWorker } from '../scripts/build.mjs'
import { headersFor } from '../scripts/headers.mjs'

const types = {
  '.html': 'text/html',
  '.js': 'text/javascript',
  '.css': 'text/css',
  '.wasm': 'application/wasm',
  '.png': 'image/png',
  '.woff2': 'font/woff2',
  '.webmanifest': 'application/manifest+json',
}

export const hashOf = body => createHash('sha256').update(body).digest('hex')

/** For a page: waits until a new version is there. */
export async function waitForVersion() {
  const registration = await navigator.serviceWorker.ready
  await registration.update()
  while (!registration.waiting)
    await new Promise(resolve => setTimeout(resolve, 50))
}

/** For a page: asks for the update as `update` of `versions.ts` does. The reload can cut the answer off. */
export async function askForUpdate() {
  const { promise, resolve } = Promise.withResolvers()
  const { port1, port2 } = new MessageChannel()
  port1.onmessage = ({ data }) => resolve(data)
  const { waiting } = await navigator.serviceWorker.ready
  waiting.postMessage('update', [port2])
  return await promise
}

/** Serves `dist` with its headers, as Cloudflare does. A test can change `files`, and take the site `offline`. */
export async function startSite(host = '127.0.0.1') {
  const files = new Map()
  for (const file of fs.globSync('**/*', { cwd: 'dist' })) {
    if (fs.statSync(`dist/${file}`).isFile() && file !== '_headers') {
      files.set(file === 'index.html'
        ? '/'
        : `/${file.replaceAll('\\', '/')}`, fs.readFileSync(`dist/${file}`))
    }
  }
  const site = {
    files,
    offline: false,
    broken: false,
    requests: [],
    /** The path of the import worker */
    reader: Array.from(files.keys()).find(file => file.startsWith('/reader/')),

    /** Makes a new version of what is in `files` now. */
    release() {
      const own = Array.from(files).filter(([url]) => url !== '/sw.js' && !url.startsWith('/signed-in.'))
      files.set('/sw.js', serviceWorker(Object.fromEntries(own.map(([url, body]) => [
        url,
        hashOf(body),
      ]))))
    },
  }
  const server = http.createServer(({ url }, response) => {
    site.requests.push(url)
    if (site.offline) {
      response.destroy()
      return
    }
    const body = files.get(url)
    const type = types[path.extname(url === '/'
      ? 'index.html'
      : url)] ?? 'text/plain'
    response.writeHead(body || url === '/probe'
      ? 200
      : 404, {
      ...headersFor(url),
      'Content-Type': type,
      'Cache-Control': 'no-store',
    })
    response.end(site.broken && url === '/licenses.txt'
      ? '<html>login</html>'
      : body)
  })
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve))
  return Object.assign(site, {
    origin: `http://${host}:${server.address().port}`,
    close: () => server.close(),
  })
}

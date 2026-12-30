// The build supplies the version, files and required response headers.
export function serve(version, files, policies) {
  const scope = globalThis
  const prefix = 'y3p-'
  const current = prefix + version
  scope.addEventListener('install', (event) => {
    event.waitUntil(download())
  })

  async function download() {
    const cache = await caches.open(current)
    const results = await Promise.allSettled(Object.entries(files).map(async ([path, hash]) => {
      const response = await fetch(path, { cache: 'no-store', redirect: 'error', credentials: 'omit' })
      const headers = policies[path.startsWith('/reader/')
        ? 1
        : 0]
      if (response.status !== 200 || Object.entries(headers).some(([key, value]) => response.headers.get(key) !== value))
        throw new Error(path)
      const digest = await crypto.subtle.digest('SHA-256', await response.clone().arrayBuffer())
      if (new Uint8Array(digest).toHex() !== hash)
        throw new Error(path)
      await cache.put(path, response)
    }))
    const failed = results.find(result => result.status === 'rejected')
    if (failed) {
      await caches.delete(current)
      throw failed.reason
    }
  }

  function save(client) {
    return new Promise((resolve) => {
      const channel = new MessageChannel()
      const timeout = setTimeout(resolve, 15000, false)
      channel.port1.onmessage = ({ data }) => {
        clearTimeout(timeout)
        resolve(data === true)
      }
      client.postMessage('save', [channel.port2])
    })
  }

  const previous = new Map()
  const tabs = () => scope.clients.matchAll({ type: 'window', includeUncontrolled: true })
  scope.addEventListener('message', (event) => {
    if (event.data === 'loaded' && previous.size)
      event.waitUntil(retire())
    if (event.data === 'update')
      event.waitUntil(update().then(isSaved => event.ports[0].postMessage(isSaved)))
  })

  async function update() {
    const open = await tabs()
    const isSaved = (await Promise.all(open.map(save))).every(Boolean)
      && (await tabs()).every(tab => open.some(old => old.id === tab.id))
    if (isSaved)
      await scope.skipWaiting()
    return isSaved
  }

  // Keep the last tabs' hashed chunks available until their reloads finish.
  const reloading = new Set()
  scope.addEventListener('activate', (event) => {
    event.waitUntil(activate())
  })

  async function activate() {
    for (const tab of await tabs())
      reloading.add(tab.id)
    for (const name of await caches.keys()) {
      if (!name.startsWith(prefix) || name === current)
        continue
      if (!reloading.size) {
        await caches.delete(name)
        continue
      }
      const cache = await caches.open(name)
      for (const request of await cache.keys()) {
        const { pathname } = new URL(request.url)
        if (/^\/(?:assets|reader)\//.test(pathname))
          previous.set(pathname, name)
      }
    }
    await scope.clients.claim()
  }

  async function retire() {
    if ((await tabs()).some(tab => reloading.has(tab.id)))
      return
    const old = new Set(previous.values())
    previous.clear()
    await Promise.all(Array.from(old, name => caches.delete(name)))
  }

  scope.addEventListener('fetch', (event) => {
    const request = event.request
    const url = new URL(request.url)
    if (request.method !== 'GET' || url.origin !== location.origin)
      return
    // Links from other places can add a query, which the page ignores.
    if (request.mode === 'navigate' && url.pathname === '/')
      url.search = ''
    if (url.search)
      return
    const cacheName = Object.hasOwn(files, url.pathname)
      ? current
      : reloading.has(event.clientId) && previous.get(url.pathname)
    if (cacheName)
      event.respondWith(caches.match(url, { cacheName }).then(response => response ?? Response.error()))
  })
}

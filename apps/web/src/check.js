// A classic script. Even a browser that cannot parse the app can say what is missing.
export function checkBrowser(messages) {
  const agent = navigator.userAgent
  const version = /(Chrome|Firefox|Version)\/(\d+)/.exec(agent)
  const missing = []
  const floor = { Chrome: 157, Firefox: 151, Version: 26 }
  if (version && Number(version[2]) < floor[version[1]]) {
    missing.push(`${version[1] === 'Version'
      ? 'Safari'
      : version[1]} ${floor[version[1]]}`)
  }
  function need(feature, name) {
    if (!feature)
      missing.push(name)
  }
  need(window.isSecureContext, 'HTTPS')
  need(window.WebAssembly && window.WebAssembly.compileStreaming, 'WebAssembly')
  need(window.crypto && window.crypto.subtle, 'Web Crypto')
  need(window.indexedDB, 'IndexedDB')
  need(navigator.storage && navigator.storage.getDirectory, 'OPFS')
  need(navigator.locks, 'Web Locks')
  need(navigator.serviceWorker, 'Service Worker')
  need(window.caches, 'Cache Storage')
  need(window.Worker, 'Web Workers')
  need(window.BroadcastChannel, 'BroadcastChannel')
  need(window.Uint8Array && Uint8Array.fromHex && Uint8Array.fromBase64, 'Uint8Array.fromHex/fromBase64')
  if (missing.length) {
    const code = (navigator.language || 'en').split('-')[0]
    document.getElementById('app').textContent = `${messages[code] || messages.en}: ${missing.join(', ')}`
  }
}

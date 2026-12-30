import { serve } from '@local/app/import/serve'
import { loadImport } from '@y3p/import'

// Start fetching our Wasm while we still can. serve() waits for the same load before reading any job.
// Waiting here would miss the first message, which Firefox delivers while the module loads.
void loadImport().catch(() => close())
remove(globalThis, [
  'fetch',
  'XMLHttpRequest',
  'WebSocket',
  'WebSocketStream',
  'EventSource',
  'WebTransport',
  'importScripts',
  'Worker',
  'SharedWorker',
  'BroadcastChannel',
  'indexedDB',
  'caches',
  'Notification',
  'FontFace',
  'fonts',
  'chrome',
  'browser',
  'RTCPeerConnection',
  'TCPSocket',
])
remove(navigator, [
  'serial',
  'storage',
  'locks',
  'sendBeacon',
  'serviceWorker',
  'storageBuckets',
  'permissions',
])
serve()

function remove(target: object, names: string[]): void {
  for (const name of names) {
    for (let owner: object | null = target; owner; owner = Object.getPrototypeOf(owner)) {
      if (owner !== Object.prototype || Object.hasOwn(owner, name))
        Object.defineProperty(owner, name, { value: undefined, configurable: false, writable: false })
      if (Reflect.get(owner, name) !== undefined)
        throw new Error('Cannot isolate the import worker')
    }
  }
}

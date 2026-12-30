import { computed, shallowRef } from 'vue'
import { serviceWorkerURL } from './workers'

/** In milliseconds. The new worker gives each tab 15 seconds to save. */
const LIMIT = 20_000

/** Before an update, `save` puts what is open in this tab where it stays. If it throws, no tab is updated. */
export function versions(save: () => Promise<void>) {
  const workers = navigator.serviceWorker
  let controlled = !!workers.controller
  workers.controller?.postMessage('loaded')
  const waiting = shallowRef<ServiceWorker>()
  workers.addEventListener('message', async ({ data, ports }) => {
    if (data === 'save' && ports[0]) {
      try {
        await save()
        controlled = true
        ports[0].postMessage(true)
      }
      catch {
        ports[0].postMessage(false)
      }
    }
  })
  workers.addEventListener('controllerchange', () => {
    if (controlled)
      location.reload()
    controlled = true
  })
  if (!import.meta.env.DEV) {
    void workers.register(serviceWorkerURL, { updateViaCache: 'none' }).then((registration) => {
      function changed() {
        waiting.value = registration.waiting ?? undefined
      }
      function watch() {
        registration.installing?.addEventListener('statechange', changed)
        changed()
      }
      registration.addEventListener('updatefound', watch)
      watch()
      // The app also works without it, but then only with a network.
    }).catch(() => {})
  }
  return {
    waiting: computed(() => !!waiting.value),

    /** `done` reloads every tab. `refused`: one could not save or did not answer. */
    async update(): Promise<'done' | 'refused'> {
      const { promise, resolve } = Promise.withResolvers<boolean>()
      const channel = new MessageChannel()
      channel.port1.onmessage = ({ data }) => resolve(data)
      setTimeout(resolve, LIMIT, false)
      waiting.value?.postMessage('update', [channel.port2])
      const isDone = await promise
      channel.port1.close()
      return isDone
        ? 'done'
        : 'refused'
    },
  }
}

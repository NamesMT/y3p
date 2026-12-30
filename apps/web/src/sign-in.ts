import type { Platform } from '@local/app/platform'
import { shallowRef } from 'vue'

let reserved: Window | null | undefined
const cancel = shallowRef<() => void>()

export const signIn: Platform['signIn'] = {
  clients: {
    googleDrive: import.meta.env.VITE_GOOGLE_CLIENT_ID,
    oneDrive: import.meta.env.VITE_MICROSOFT_CLIENT_ID,
  },
  returnAddress: () => new URL('/signed-in.html', location.origin).href,

  get cancel() {
    return cancel.value
  },
  prepare() {
    cancel.value?.()
    reserved = window.open()
    function release() {
      if (cancel.value === release) {
        reserved?.close()
        reserved = null
        cancel.value = undefined
      }
    }
    cancel.value = release
    return release
  },
  async visit(address, interactive) {
    if (!interactive)
      return null
    const popup = reserved === undefined
      ? window.open()
      : reserved
    reserved = undefined
    cancel.value = undefined
    if (!popup)
      return null

    // COOP cuts the window off as soon as it leaves our origin. Only the user can tell us they gave up.
    const state = new URL(address).searchParams.get('state')
    const channel = new BroadcastChannel(`sign-in-${state}`)
    const { promise, resolve } = Promise.withResolvers<string | null>()
    const stop = () => resolve(null)
    try {
      cancel.value = stop
      channel.onmessage = ({ data }) => {
        if (typeof data === 'string' && new URLSearchParams(URL.parse(data)?.hash.slice(1)).get('state') === state) {
          channel.postMessage('received')
          resolve(data)
        }
      }
      popup.location.replace(address)
      return await promise
    }
    finally {
      channel.close()
      if (cancel.value === stop)
        cancel.value = undefined
    }
  },
}

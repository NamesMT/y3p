import type { Values } from '@local/app/platform'

function valuesOf(area: chrome.storage.StorageArea): Values {
  return {
    get: <T>(names: string | string[] | null) => area.get<Record<string, unknown>>(names) as Promise<T>,
    set: values => area.set(values),
    remove: names => area.remove(names),
    watch(changed) {
      area.onChanged.addListener(changed)
      return () => area.onChanged.removeListener(changed)
    },
  }
}

/** The part of the platform that the background worker has too. Web pages can read neither of them. */
export const values = {
  local: valuesOf(chrome.storage.local),
  session: valuesOf(chrome.storage.session),
}

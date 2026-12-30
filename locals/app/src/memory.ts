import type { Values } from './platform'
import { wipe } from './vault/protocol'

/** `Values` in the memory of one page. Keys that are replaced or removed are wiped. */
export function valuesInMemory(): Values & { all: Record<string, unknown> } {
  const all: Record<string, unknown> = {}
  const listeners = new Set<Parameters<Values['watch']>[0]>()
  const tell = (changes: Record<string, { newValue?: unknown }>) => listeners.forEach(changed => changed(changes))
  return {
    all,
    async get(names) {
      const wanted = names === null
        ? Object.keys(all)
        : [names].flat().filter(name => name in all)
      return structuredClone(Object.fromEntries(wanted.map(name => [name, all[name]]))) as any
    },
    async set(values) {
      const copy: Record<string, unknown> = structuredClone(values) as any
      Object.keys(copy).forEach(name => wipe(all[name]))
      Object.assign(all, copy)
      tell(Object.fromEntries(Object.entries(copy).map(([name, newValue]) => [
        name,
        { newValue },
      ])))
    },
    async remove(names) {
      const gone = [names].flat().filter(name => name in all)
      gone.forEach((name) => {
        wipe(all[name])
        delete all[name]
      })
      if (gone.length)
        tell(Object.fromEntries(gone.map(name => [name, {}])))
    },
    watch(changed) {
      listeners.add(changed)
      return () => void listeners.delete(changed)
    },
  }
}

import type { EntryView, VaultView } from '@local/ui'
import type { Vaults } from './vault/client'
import { expect, it, vi } from 'vitest'
import { ref } from 'vue'
import { useMove } from './useMove'

const toasts: string[] = []
vi.mock('@local/ui', () => ({
  toast(text: string) {
    toasts.push(text)
    return () => {}
  },
  vaultName: ({ name }: { name: string }) => name,
}))

it.each([false, true])('says to keep the vault if something for a newer version is only there: %s', async (hasUnknown) => {
  toasts.length = 0
  const [from, to] = [
    { number: 1, name: 'Home', open: true },
    { number: 2, name: 'Work', open: true },
  ] as VaultView[]
  const entry = { id: 'aa', name: 'Shop', inTrashSince: null } as EntryView
  const moving = useMove({
    views: ref([from, to]),
    move: async () => ({
      moved: ['aa'],
      refused: [],
      damaged: [],
      conflicts: [],
      hasUnknown,
    }),
  } as unknown as Vaults, {
    withAll: (_, __, run) => run(),
  }, ref(from!), ref([entry]))
  moving.ask(entry)
  await moving.move(2)
  expect(toasts).toEqual([
    hasUnknown
      ? 'Moved Shop to Work. Something that only a newer version of y3p understands is still only in Home. Keep Home, and update y3p.'
      : 'Moved Shop to Work.',
  ])
})

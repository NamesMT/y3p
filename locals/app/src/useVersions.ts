import type { EntryView, Problem, VaultView, VersionsView } from '@local/ui'
import type { HistoryField } from '@y3p/core'
import type { ComputedRef, Ref } from 'vue'
import type { Locked } from './useLocked'
import type { Vaults } from './vault/client'
import { t } from '@local/locales'
import { toast } from '@local/ui'
import { computed, ref, shallowRef, watch } from 'vue'
import { copy as copyText } from './clipboard'
import { codeOf } from './vault/protocol'
import { errorText } from './vault/texts'

interface ShownVersion { field: HistoryField, id: string, text: string }

interface VersionsOfPage {
  /** Whose versions are on the screen. `null` if none are. */
  entry: ComputedRef<EntryView | null>
  /** `null` until they are read */
  fields: Readonly<Ref<VersionsView[] | null>>
  /** One at a time. It goes when the vault locks. */
  shown: Readonly<Ref<ShownVersion | null>>
  saving: Readonly<Ref<boolean>>
  /** Why something was not saved */
  problem: Readonly<Ref<Problem | null>>
  /** Why the versions could not be read. What `fields` has is older then. */
  unread: Readonly<Ref<Problem | null>>
  read: () => Promise<void>
  open: (entry: string) => void
  close: () => void
  show: (field: HistoryField, version: string) => Promise<void>
  hide: () => void
  copy: (field: HistoryField, version: string) => Promise<void>
  /** `lost`: see `chooseVersion` */
  choose: (field: HistoryField, version: string, lost: string[]) => Promise<void>
  clear: (field: HistoryField, alsoCopies: boolean) => Promise<void>
}

/** The earlier versions of one entry of the current vault. With the extra lock, the page has its key until it is closed. */
export function useVersions(vaults: Vaults, { withKey, letGo, tell }: Pick<Locked, 'withKey' | 'letGo' | 'tell'>, current: Readonly<Ref<VaultView | null>>, entries: Readonly<Ref<EntryView[]>>): VersionsOfPage {
  const id = ref<string | null>(null)
  const entry = computed(() => entries.value.find(entry => entry.id === id.value && entry.inTrashSince === null) ?? null)
  const fields = shallowRef<VersionsView[] | null>(null)
  const shown = shallowRef<ShownVersion | null>(null)
  const saving = ref(false)
  const problem = ref<Problem | null>(null)
  const unread = ref<Problem | null>(null)
  /** What the user wants to see: an answer for anything else is late. */
  let wanted: object | null = null
  let copies = 0
  let reads = 0
  let vault: number | null = null
  /** Keeps the key: another one each time that the page is opened. */
  let owner = {}

  function hide(): void {
    wanted = null
    shown.value = null
  }
  function close(): void {
    reads++
    copies++
    hide()
    id.value = null
    fields.value = null
    problem.value = null
    unread.value = null
    letGo(owner)
  }

  // Before anything is drawn: a locked vault leaves nothing here.
  watch([
    () => current.value?.number,
    () => current.value?.open,
  ], close, { flush: 'sync' })

  function withLock<T>(run: (vault: number, entry: string) => Promise<T>): Promise<T> {
    const [number, entry] = [vault!, id.value!]
    return withKey(number, { entry, keeps: owner }, () => run(number, entry))
  }

  /** `asks`: only for what the user has just clicked */
  async function read(asks = true): Promise<void> {
    const now = id.value
    if (!now)
      return
    const turn = ++reads
    try {
      const found = await (asks
        ? withLock((vault, entry) => vaults.run(vault, 'versions', entry))
        : vaults.run(vault!, 'versions', now))
      if (turn !== reads)
        return
      fields.value = found
      unread.value = null
      const { field, id } = shown.value ?? {}
      if (id && !found.some(group => group.field === field && group.versions.some(version => version.id === id)))
        hide()
    }
    catch (error) {
      if (turn !== reads)
        return
      const code = codeOf(error)
      // The user did not open the extra lock, or its key is gone because another vault locked.
      if (code === 'GivenUp' || code === 'Locked')
        return close()
      unread.value = {
        text: errorText(code),
      }
    }
  }
  // Somebody may have saved, here or in another page.
  watch(entries, () => {
    if (id.value && !entry.value)
      close()
    // The user is perhaps being asked.
    else if (fields.value)
      void read(false)
  })

  async function textOf(field: HistoryField, version: string): Promise<string> {
    const found = await withLock((vault, entry) => vaults.run(vault, 'version', entry, field, version))
    if (fields.value?.some(group => group.field === field && group.versions.some(({ id, locked }) => id === version && locked)))
      void read(false)
    return found.text
  }

  async function copy(field: HistoryField, version: string): Promise<void> {
    const turn = ++copies
    let isCopied = false
    try {
      isCopied = await copyText(textOf(field, version).then((text) => {
        // The last click counts, and nothing of a vault that was locked since is copied.
        if (turn !== copies)
          throw new Error('Late')
        return text
      }, (error) => {
        if (codeOf(error) === 'GivenUp')
          copies++
        throw error
      }))
    }
    catch {}
    if (turn !== copies)
      return
    if (isCopied) {
      toast(t('page.versionCopied', { field }))
    }
    else {
      toast(t('page.versionNotCopied', { field }), {
        label: t('common.tryAgain'),
        run: () => void copy(field, version),
      })
    }
  }

  async function save(change: (vault: number, entry: string) => Promise<unknown>, done: string): Promise<void> {
    if (saving.value || !id.value)
      return
    saving.value = true
    problem.value = null
    const entry = id.value
    try {
      await withLock(change)
      toast(done)
    }
    catch (error) {
      const code = codeOf(error)
      if (code === 'GivenUp')
        return
      if (code === 'NotKnown') {
        toast(errorText(code))
      }
      else if (id.value === entry) {
        problem.value = {
          text: errorText(code),
        }
      }
    }
    finally {
      saving.value = false
    }
    await read()
  }

  return {
    entry,
    fields,
    shown,
    saving,
    problem,
    unread,
    read: () => read(),
    close,
    hide,

    open(entry) {
      close()
      id.value = entry
      owner = {}
      vault = current.value!.number
      void read()
    },

    async show(field, version) {
      hide()
      const mine = wanted = {}
      try {
        const text = await textOf(field, version)
        if (wanted === mine)
          shown.value = { field, id: version, text }
      }
      catch (error) {
        const code = codeOf(error)
        if (wanted === mine && code !== 'GivenUp')
          toast(errorText(code))
      }
    },

    copy,

    choose: (field, version, lost) => save(async (vault, entry) => tell(vault, entry, await vaults.run(vault, 'chooseVersion', entry, field, version, lost)), t('page.saved')),
    clear: (field, alsoCopies) => save((vault, entry) => vaults.run(vault, 'clearVersions', entry, field, alsoCopies), t(alsoCopies
      ? 'page.versionsAndCopiesCleared'
      : 'page.versionsCleared')),
  }
}

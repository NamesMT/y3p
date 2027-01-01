import type { Vaults } from '@local/app/vault/client'
import type { EntryView, FormChanges, VaultView } from '@local/ui'
import type { Ref } from 'vue'
import type { Login } from './fill/login'
import { vaultName } from '@local/ui'
import { websiteAddress } from '@y3p/core'
import { computed, ref, shallowRef, watch } from 'vue'
import { entriesFor } from './fill/known'
import { readLogin } from './fill/login'
import { forgetLogin, LIMIT, takeLogin } from './fill/waiting-login'

/** Runs in the page, so it says nothing that is not in `readLogin`. */
async function readFrom(tab: number, onlyWhether: boolean) {
  const [done] = await chrome.scripting.executeScript({
    target: { tabId: tab },
    func: readLogin,
    args: [onlyWhether],
    injectImmediately: true,
  })
  const { url } = await chrome.tabs.get(tab)
  const origin = url && websiteAddress(url)
  return origin && done?.result?.origin === origin
    ? done.result
    : null
}

/** A login that somebody typed on the page behind the popup, or a moment ago on the one before it. */
export function useLogin(vaults: Pick<Vaults, 'run' | 'entries' | 'views' | 'isReady'>, current: Readonly<Ref<VaultView | null>>, { add, edit }: {
  /** Opens a form that begins with these. */
  add: (changes: FormChanges) => Promise<void>
  edit: (number: number, id: string, changes: FormChanges) => Promise<void>
}) {
  const tab = ref<number>()
  const found = shallowRef<{ origin: string, login: Login, until: number } | null>(null)
  /** There is one in the fields of the page, and nobody has read it. */
  const isTyped = ref(false)
  /** The user has asked for it, so nothing more is asked than it needs. */
  let isAsked = false

  async function look(): Promise<void> {
    const [{ id } = {}] = await chrome.tabs.query({ active: true, currentWindow: true })
    tab.value = id
    if (id === undefined)
      return
    const waiting = await takeLogin(id).catch(() => null)
    if (waiting) {
      isAsked = waiting.isAsked
      found.value = waiting
    }
    else {
      isTyped.value = (await readFrom(id, true))?.isTyped ?? false
    }
  }
  look().catch(() => {})

  // What it is in the open vaults.

  const open = computed(() => vaults.views.value
    .filter(({ open, removed }) => open && !removed)
    .map(vault => ({ vault, entries: vaults.entries(vault.number).value })))
  const fitting = shallowRef<{ isKnown: boolean, entries: { entry: EntryView, number: number, vault: string | null }[] } | null>(null)
  // As in the background worker: nothing stays longer, or after a vault was locked.
  watch(found, (now, _, onCleanup) => {
    const timer = now && setTimeout(() => found.value = null, now.until - Date.now())
    onCleanup(() => clearTimeout(timer ?? undefined))
  })
  watch(() => open.value.length, (now, before) => {
    if (now < before)
      found.value = null
  })
  watch([found, open, vaults.isReady], async ([found, open, isReady], _, onCleanup) => {
    let isLate = false
    onCleanup(() => isLate = true)
    if (!found || !open.length || !isReady) {
      fitting.value = null
      return
    }
    const { origin, login } = found
    let isKnown = false
    const entries = (await Promise.all(open.map(async ({ vault, entries }) => {
      const fits = await entriesFor(entries, origin, login)
      for (const { id } of fits) {
        // With the extra lock, or if it cannot be read, nobody knows it.
        if (await vaults.run(vault.number, 'hasPassword', id, login.password).catch(() => false))
          isKnown = true
      }
      return vault.readOnly
        ? []
        : fits.filter(({ canEdit }) => canEdit).map(entry => ({
            entry,
            number: vault.number,
            vault: open.length > 1
              ? vaultName(vault)
              : null,
          }))
    }))).flat()
    if (isLate)
      return
    fitting.value = { isKnown, entries }
    if (isAsked && !isKnown && !entries.length && current.value?.open && !current.value.readOnly)
      await save()
  })

  function forget(): void {
    found.value = null
    isTyped.value = false
    isAsked = false
    if (tab.value !== undefined)
      void forgetLogin(tab.value).catch(() => {})
  }

  /** Gives it away only when it is in a draft: see `forms.add`. */
  async function save(): Promise<void> {
    if (!found.value)
      return
    const { origin, login: { account, password } } = found.value
    isAsked = false
    await add({
      name: new URL(origin).hostname.replace(/^www\./, ''),
      ...account && { account },
      secret: password,
      websites: [
        { address: origin, subdomains: false },
      ],
    })
  }

  return {
    found,
    isTyped,
    entries: computed(() => fitting.value?.entries ?? []),
    state: computed(() => {
      if (!found.value)
        return null
      if (!open.value.length)
        return 'unlock'
      return fitting.value && (fitting.value.isKnown
        ? 'known'
        : 'choose')
    }),
    save,
    forget,
    async update(number: number, id: string): Promise<void> {
      const chosen = fitting.value?.entries.find(fits => fits.number === number && fits.entry.id === id)
      if (!found.value || !chosen)
        return
      const { account, password } = found.value.login
      await edit(number, id, {
        secret: password,
        ...account && !chosen.entry.account && { account },
      })
    },
    /** After a click on it. `false` if there is none any more. */
    async read(): Promise<boolean> {
      isTyped.value = false
      const typed = tab.value === undefined
        ? null
        : await readFrom(tab.value, false).catch(() => null)
      if (!typed?.login)
        return false
      isAsked = true
      found.value = { origin: typed.origin, login: typed.login, until: Date.now() + LIMIT }
      return true
    },
  }
}

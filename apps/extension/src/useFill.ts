import type { Locked } from '@local/app/useLocked'
import type { Vaults } from '@local/app/vault/client'
import type { EntryView, Outcome, PopupProblem, VaultView } from '@local/ui'
import type { EntryType } from '@y3p/core'
import type { Ref } from 'vue'
import { deviceSettings } from '@local/app/settings'
import { secretFields } from '@local/app/useEntries'
import { codeOf } from '@local/app/vault/protocol'
import { errorText } from '@local/app/vault/texts'
import { toast } from '@local/ui'
import { websiteAddress } from '@y3p/core'
import { computed, onScopeDispose, ref, shallowRef, watch } from 'vue'
import { fillable, fillEntry } from './fill/entry'
import { problemOf, takeProblem } from './fill/problem'
import { siteToRemember } from './fill/remember'

interface Question {
  /** Another one for each question, also about the same entry */
  turn: number
  /** Of the vault */
  number: number
  id: string
  website: string
  /** The user wants it filled now, so a yes does that too. */
  fills?: boolean
}

/** In milliseconds: how long the list says that something was filled. */
const SAID = 5000

/**
 * Filling, for the popup: the page that is open, what fits it, and what became of it. If an entry has the extra lock, the
 * user is asked each time, and sees which website gets the secret.
 */
export function useFill(vaults: Pick<Vaults, 'run' | 'entries' | 'views'>, { withKey, tell }: Pick<Locked, 'withKey' | 'tell'>, current: Readonly<Ref<VaultView | null>>) {
  let target = ''
  const tab = shallowRef<chrome.tabs.Tab>()
  /** Its address, if Chrome gives it and something may be filled there */
  const website = computed(() => (tab.value?.url && websiteAddress(tab.value.url)) || null)

  async function look(): Promise<void> {
    [tab.value] = await chrome.tabs.query({ active: true, currentWindow: true }).catch(() => [])
  }

  // What fits the page, in all open vaults.

  const open = computed(() => vaults.views.value
    .filter(({ open, removed }) => open && !removed)
    .map(vault => ({ vault, entries: vaults.entries(vault.number).value })))
  const found = shallowRef(new Map<number, string[]>())
  watch([website, open], async ([website, open], _, onCleanup) => {
    let isLate = false
    onCleanup(() => isLate = true)
    const fitting = website
      ? await Promise.all(open.map(async ({ vault, entries }) =>
          [
            vault.number,
            (await fillable(entries, website)).map(({ id }) => id),
          ] as const))
      : []
    if (!isLate)
      found.value = new Map(fitting)
  }, { immediate: true })
  const matching = computed(() => found.value.get(current.value?.number ?? 0) ?? [])
  /** Another open vault that has something for the page, while this one has nothing */
  const other = computed(() => matching.value.length
    ? null
    : open.value.find(({ vault }) => found.value.get(vault.number)?.length)?.vault ?? null)

  /** What the page of the shortcut asks for */
  const askedFor = ref<EntryType | null>(null)
  /** What to show first: that, or else a kind that fits the page. `null` if any is as good. */
  const firstKind = computed(() => {
    const fitting = current.value
      ? vaults.entries(current.value.number).value.filter(({ id }) => matching.value.includes(id)).map(({ kind }) => kind)
      : []
    return askedFor.value ?? (['code', 'password'] as const).find(kind => fitting.includes(kind)) ?? null
  })

  // Filling.

  const problem = shallowRef<PopupProblem | null>(null)
  const question = shallowRef<Question | null>(null)
  /** Goes up with each question and each end of one, so that a late one does not appear. */
  let turn = 0
  function ask(asks: Omit<Question, 'turn'> | null): void {
    turn++
    question.value = asks && { ...asks, turn }
  }
  /** That, with the entry as it is now. Another page can throw the entry away or give it a website meanwhile. */
  const asked = computed(() => {
    const entry = question.value && vaults.entries(question.value.number).value.find(({ id }) => id === question.value!.id)
    return entry && entry.inTrashSince === null && !entry.websites.some(({ address }) => address === question.value!.website)
      ? { ...question.value!, entry }
      : null
  })
  /** The popup was opened to fill the page: a click on an entry is for that. */
  const picks = ref(false)
  const filling = ref<string | null>(null)
  const outcome = shallowRef<Outcome | null>(null)
  let timer: ReturnType<typeof setTimeout> | undefined

  function say(said: Outcome | null): void {
    clearTimeout(timer)
    outcome.value = said
    if (said)
      timer = setTimeout(() => outcome.value = null, SAID)
  }

  async function fill(id: string): Promise<void> {
    const entry = entryOf(id)
    if (entry && website.value)
      await fillOn(entry, website.value)
  }

  async function fillOn(entry: EntryView, address: string, once = false): Promise<void> {
    const { number } = current.value!
    const { id } = entry
    if (filling.value !== null || tab.value?.id === undefined)
      return
    filling.value = id
    ask(null)
    // Before trying again: only then is it new when it comes back.
    problem.value = null
    say(null)
    try {
      const tabId = tab.value.id
      // After the question, it looks at the page again: that can be another one by now.
      const result = await withKey(number, { entry: id, host: address }, () => fillEntry(tabId, vaults, number, entry, address, once, target))
      if (result.state !== 'filled')
        problem.value = problemOf(result)
      else
        picks.value = false
      if (result.state === 'filled' && current.value?.number === number)
        say({ id, type: 'filled', address })
    }
    catch (error) {
      const code = codeOf(error)
      if (code === 'NotFound' && entry.kind === 'password')
        problem.value = { type: 'nothingForPage' }
      else if (code === 'Damaged')
        problem.value = { type: 'unreadable', field: secretFields[entry.kind!], name: entry.name }
      else if (code !== 'GivenUp')
        toast(errorText(code))
    }
    finally {
      filling.value = null
    }
  }

  function entryOf(id: string): EntryView | undefined {
    return vaults.entries(current.value!.number).value.find(entry => entry.id === id)
  }

  // From the shortcut and the right-click menu: the user chooses what to fill.

  let isSaving = false

  /** Whether the page can take entries of this kind. */
  const picksKind = (kind: EntryType) => picks.value && !!website.value && kind !== 'token' && (askedFor.value ?? kind) === kind

  /**
   * What a click on an entry was for: `done` here, or it only `asks`, and the entry is copied too. `waits`: nothing
   * happens. `null`: only to copy. The second click on an entry without a website is a yes. `once`: with Ctrl, to fill it
   * without remembering the website. An entry of another website is filled only with a button of the question: this page
   * can look like the right one, and two fast clicks read nothing.
   */
  function pick(id: string, once = false): 'done' | 'asks' | 'waits' | null {
    const entry = entryOf(id)
    if (!entry?.kind || !picksKind(entry.kind))
      return null
    const { number } = current.value!
    const address = website.value!
    // Or it is not known yet what fits.
    if (isSaving || filling.value !== null || !found.value.has(number))
      return 'waits'
    if (matching.value.includes(id)) {
      void fill(id)
      return 'done'
    }
    const isAsked = asked.value?.fills && asked.value.id === id
    if (!entry.websites.length && (once || isAsked)) {
      void (isAsked && !once && entry.canEdit
        ? allow()
        : fillOn(entry, address, true))
      return 'done'
    }
    if (isAsked)
      return 'waits'
    ask({
      number,
      id,
      website: address,
      fills: true,
    })
    return 'asks'
  }

  /** The other yes to that question: the entry does not get the website. */
  async function fillOnce(): Promise<void> {
    if (asked.value?.fills && !isSaving)
      await fillOn(asked.value.entry, asked.value.website, true)
  }

  // Remembering a website.

  /** After a code is on the clipboard: asks whether y3p may fill it here, if that is new. */
  async function copied(id: string): Promise<void> {
    // Copied again, below the question whether to fill it
    if (asked.value?.fills && asked.value.id === id)
      return
    const { number } = current.value!
    const entry = entryOf(id)
    ask(null)
    const mine = turn
    if (!entry)
      return
    // The page can have changed since the popup opened.
    await look()
    const isWanted = await deviceSettings.getValue().then(({ rememberWebsites }) => rememberWebsites, () => false)
    const address = await siteToRemember(entry, tab.value?.url, isWanted)
    if (address && turn === mine && current.value?.number === number && current.value.open)
      ask({ number, id, website: address })
  }

  async function allow(): Promise<void> {
    if (!asked.value || isSaving || filling.value !== null)
      return
    const { number, entry, website, fills } = asked.value
    const answered = question.value
    isSaving = true
    try {
      await withKey(number, { entry: entry.id, host: website }, async () => {
        const unsealed = await vaults.run(number, 'addWebsite', entry.id, website)
        if (question.value !== answered)
          return
        ask(null)
        if (fills) {
          // The vault says it only later.
          await fillOn({
            ...entry,
            websites: [
              ...entry.websites,
              { address: website, subdomains: false },
            ],
          }, website)
        }
        tell(number, entry.id, unsealed)
      })
    }
    catch (error) {
      const code = codeOf(error)
      // The question stays, for another try.
      if (code !== 'GivenUp')
        toast(errorText(code))
    }
    finally {
      isSaving = false
    }
  }

  // It names the page too.
  watch(website, (now) => {
    if (question.value && question.value.website !== now)
      ask(null)
  })
  // It names an entry, so it goes with the vault.
  watch([
    () => current.value?.number,
    () => current.value?.open,
  ], () => {
    ask(null)
    say(null)
  }, { flush: 'sync' })
  onScopeDispose(() => clearTimeout(timer))

  const quickPassword = ref(false)
  const ready = look()
  // The background worker opened the popup, and says why.
  takeProblem().then(async (kept) => {
    if (kept?.quick) {
      await ready
      if (tab.value?.id !== kept.quick.tab || !tab.value.url || new URL(tab.value.url).origin !== kept.quick.origin)
        return
      target = kept.quick.token
      quickPassword.value = kept.kind === 'password'
    }
    problem.value ??= kept?.problem ?? null
    askedFor.value = kept?.kind ?? null
    picks.value = kept?.picks ?? false
  }, () => {})

  return {
    website,
    quickPassword,
    matching,
    firstKind,
    other,
    problem,
    filling,
    outcome,
    fill,
    /** Everything that fits is known, and this vault has nothing of this kind. */
    hasNoMatch: (kind: EntryType) => found.value.has(current.value?.number ?? 0)
      && !vaults.entries(current.value!.number).value.some(entry => entry.kind === kind && matching.value.includes(entry.id)),
    pick,
    picksKind,
    fillOnce,
    asked,
    copied,
    allow,
    refuse: () => ask(null),
    /** The way on of its own problem. `false` if it is not from here. */
    act(given: PopupProblem): boolean {
      if (given !== problem.value)
        return false
      problem.value = null
      void look()
      return true
    },
  }
}

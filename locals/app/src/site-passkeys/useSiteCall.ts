import type { EntryView, FittingPasskey, PasskeyOffer, PasskeyWebsite, SiteVerification } from '@local/ui'
import type { Passkey } from '../passkey'
import type { Locked } from '../useLocked'
import type { Vaults } from '../vault/client'
import type { NewPasskeyEntry } from './operations'
import type { SiteAnswer, SiteCredentialJSON, WaitingCall } from './types'
import { computed, onScopeDispose, ref, shallowReactive, shallowRef, watch } from 'vue'
import { hasPasskeys } from '../passkey'
import { codeOf, VaultError } from '../vault/protocol'
import { errorText } from '../vault/texts'
import { companions, excluded, fitting, prfOf, rpIdOf } from './fitting'
import { withSitePasskeys } from './known'
import { websiteOf } from './names'

/** What reaches the page of the website, and the place where the user is asked. */
export interface SiteChannel {
  /** `false`: the page is gone, or has stopped waiting. */
  answer: (waiting: WaitingCall, answer: SiteAnswer) => Promise<boolean>
  isWaiting: (waiting: WaitingCall) => Promise<boolean>
  /** From now on, or no longer: a passkey is being saved, so the page cannot take the window away. */
  hold: (waiting: WaitingCall, isHeld: boolean) => Promise<void>
  /** There is nothing more to ask. */
  close: () => void
}

/** Where the request is */
export type SiteStep
  /** Not known yet, or over */
  = | null
    | 'locked'
    | 'signIn'
    | 'create'
    | 'exists'
    | 'time'
    | 'pageGone'
    | 'savedOnly'

/** In milliseconds: how often it looks whether the page still waits */
const LOOK = 1000
/** How long the window stays at most after a new passkey, until somebody else has the file for the storage */
const UPLOAD_LIMIT = 3000

/** The request of a website, from the question to the answer. Its origin is that of `waiting`, which has it from the browser. */
export function useSiteCall(vaults: Vaults, { confirmed, giveUp }: Pick<Locked, 'confirmed' | 'giveUp'>, waiting: WaitingCall, channel: SiteChannel) {
  const { call, asker, until } = waiting
  const working = ref(false)
  /** A vault opens. It can be open already, and its key is not kept yet. */
  const unlocking = ref(false)
  /** The vault is being changed: nobody can stop that any more. */
  const saving = ref(false)
  const problem = shallowRef<() => string>()
  const ended = ref<'time' | 'pageGone' | 'savedOnly' | 'closed'>()

  // What is known before the user is asked

  const website = shallowRef<PasskeyWebsite>(asker.origin)
  const topWebsite = shallowRef<PasskeyWebsite | null>(asker.topOrigin)
  const rpId = ref<string | null>()
  const knownNumbers = shallowRef<number[]>()
  async function look(): Promise<void> {
    knownNumbers.value = await withSitePasskeys().catch(() => [])
  }
  void Promise.all([
    websiteOf(asker.origin, waiting.related?.rpId),
    asker.topOrigin === null
      ? null
      : websiteOf(asker.topOrigin),
    rpIdOf(call, asker.origin, waiting.related),
    look(),
  ]).then(([site, top, id]) => {
    website.value = site
    topWebsite.value = top
    rpId.value = id
  })

  const usable = computed(() => vaults.views.value.filter(({ number, removed }) => !removed
    && !vaults.problems.value.some(problem => (problem.type === 'verdict' || problem.type === 'notShown') && problem.number === number)))
  const open = computed(() => usable.value.filter(({ open }) => open).map(vault => ({
    vault,
    entries: vaults.entries(vault.number).value,
  })))
  /** Those that can have something for this request */
  const locked = computed(() => usable.value.filter(({ number, open }) => !open && knownNumbers.value?.includes(number)))

  const verified = shallowReactive(new Set<number>())
  function verification(number: number, credentialId?: string): SiteVerification {
    if (verified.has(number))
      return 'confirmed'
    return prfOf(call, credentialId)
      ? 'required'
      : call.verification
  }

  const passkeys = computed((): FittingPasskey[] => {
    if (call.type !== 'get' || !rpId.value)
      return []
    return open.value
      .flatMap(({ vault, entries }) => fitting(entries, call, rpId.value!).map(entry => ({
        vault: vault.number,
        verification: verification(vault.number, entry.sitePasskey!.credentialId),
        vaultName: open.value.length > 1
          ? vault.name
          : null,
        entry,
      })))
      .sort((a, b) => b.entry.sitePasskey!.createdAt - a.entry.sitePasskey!.createdAt)
  })
  function canUseDevice(number: number) {
    return hasPasskeys() && vaults.views.value.some(view => view.number === number && view.open && view.hasPasskey)
  }
  function needsDeviceClick({ verification, entry, vault }: FittingPasskey) {
    return verification !== 'confirmed' && (verification === 'required' || entry.locked || entry.sealed.includes('sitePasskey')) && canUseDevice(vault)
  }
  const devices = new Map<number, Passkey>()
  // Only public parameters are needed ahead of the Sign in or Create passkey click.
  const candidates = computed(() => (call.type === 'get'
    ? passkeys.value.map(key => key.vault)
    : open.value.filter(({ vault }) => !vault.readOnly).map(({ vault }) => vault.number)).filter(canUseDevice))
  watch(candidates, (numbers, _, onCleanup) => {
    devices.clear()
    let stale = false
    onCleanup(() => {
      stale = true
    })
    for (const number of new Set(numbers)) {
      void vaults.passkey(number).then((device) => {
        if (!stale && device)
          devices.set(number, device)
      }).catch(() => {})
    }
  }, { immediate: true })

  const existing = computed(() => call.type === 'create' && rpId.value
    ? open.value.map(({ entries }) => excluded(entries, call, rpId.value!)).find(entry => entry !== null) ?? null
    : null)
  const userName = call.type === 'create'
    ? call.user.name || call.user.displayName
    : ''
  /** There is another one for the same account. Not the one that is being made now. */
  const hasEarlier = computed((before?: boolean): boolean => working.value && before !== undefined
    ? before
    : call.type === 'create' && open.value.some(({ entries }) => entries.some(({ sitePasskey, inTrashSince }) => inTrashSince === null
      && sitePasskey?.rpId === rpId.value && sitePasskey?.userHandle === call.user.id)))

  type Offer = Omit<PasskeyOffer, 'verification'>
  const found = shallowRef<Offer[]>()
  const offers = computed(() => found.value
    ?.filter(({ vault }) => open.value.some(({ vault: { number } }) => number === vault.number))
    .map(offer => ({
      ...offer,
      verification: verification(offer.vault.number),
    })))
  watch([open, rpId, working], async ([open, rpId], _, onCleanup) => {
    if (call.type !== 'create' || !rpId || working.value)
      return
    let isLate = false
    onCleanup(() => isLate = true)
    const now = await Promise.all(open.filter(({ vault }) => !vault.readOnly).map(async ({ vault, entries }): Promise<Offer> => {
      const [companion = null] = await companions(entries, {
        account: userName,
        websites: [],
        sitePasskey: {
          rpId,
          credentialId: '',
          userHandle: call.user.id,
          userName,
          displayName: '',
          createdAt: 0,
        },
      })
      return { vault, companion }
    }))
    if (!isLate)
      found.value = now.sort((a, b) => Number(!!b.companion) - Number(!!a.companion))
  }, { immediate: true })

  const isKnown = computed(() => vaults.isReady.value && rpId.value !== undefined && knownNumbers.value !== undefined
    && (call.type === 'get' || !rpId.value || offers.value !== undefined))
  /** Nothing here can answer it. */
  const isForBrowser = computed(() => isKnown.value && !ended.value && !working.value && !unlocking.value && !passkeys.value.length && !existing.value && !offers.value?.length
    && (!locked.value.length || !rpId.value))
  const step = computed((): SiteStep => {
    if (ended.value) {
      return ended.value === 'closed'
        ? null
        : ended.value
    }
    if (!isKnown.value || isForBrowser.value)
      return null
    if (passkeys.value.length)
      return 'signIn'
    if (existing.value)
      return 'exists'
    return offers.value?.length
      ? 'create'
      : 'locked'
  })

  // The end of it

  async function end(why: NonNullable<typeof ended.value>, answer?: SiteAnswer): Promise<void> {
    if (ended.value)
      return
    ended.value = why
    giveUp()
    release()
    if (answer)
      await channel.answer(waiting, answer)
    if (why === 'closed')
      channel.close()
  }
  const refuse = (name: 'NotAllowedError' | 'InvalidStateError'): SiteAnswer => ({ type: 'refused', name })
  const toBrowser = () => end('closed', { type: 'browser' })

  watch(isForBrowser, async (is) => {
    if (!is)
      return
    // The vault that was just opened may be known only now.
    await look()
    if (isForBrowser.value)
      await toBrowser()
  }, { immediate: true })

  /** The page gets its answer now, and then waits no more. */
  let isAnswering = false
  /** `false`, and the user sees why. */
  async function isStillThere(): Promise<boolean> {
    if (Date.now() >= until)
      await end('time', refuse('NotAllowedError'))
    else if (!ended.value && !await channel.isWaiting(waiting) && !isAnswering)
      await end('pageGone')
    return !ended.value
  }
  let isLooking = false
  const timer = setInterval(async () => {
    if (isLooking || isAnswering || saving.value || ended.value)
      return
    isLooking = true
    await isStillThere().catch(() => {})
    isLooking = false
  }, LOOK)
  onScopeDispose(() => clearInterval(timer))

  // What opened a vault here for this request also says that it is the user.

  const confirmations = new Map<number, Promise<void>>()
  let released = false
  function release(): void {
    released = true
    for (const number of verified)
      void vaults.closeAll(number).catch(() => {})
    verified.clear()
  }
  onScopeDispose(release)
  watch(vaults.views, (views) => {
    for (const number of verified) {
      if (!views.some(view => view.number === number && view.open))
        verified.delete(number)
    }
  }, { flush: 'sync' })
  function opened(number: number, given: Parameters<Vaults['openAll']>[1]): void {
    confirmations.set(number, vaults.openAll(number, given).then(async ({ type }) => {
      if (type !== 'right')
        return
      if (released)
        await vaults.closeAll(number)
      else
        verified.add(number)
    }).catch(() => {}))
  }

  /** Asks the user who they are, if that is needed and nobody has said it for this request yet. */
  async function withUser<T>(number: number, wants: boolean, about: { entry: string | null, name: string, account: string, credentialId?: string, device?: Passkey }, run: (isVerified: boolean) => Promise<T>): Promise<T> {
    const pending = confirmations.get(number)
    if (pending)
      await pending
    if (verified.has(number) && vaults.holdsAll(number))
      return await run(true)
    const needsProof = wants || call.verification === 'required' || !!prfOf(call, about.credentialId)
    if (!needsProof) {
      try {
        return await run(false)
      }
      catch (error) {
        // It got the extra lock a moment ago.
        if (codeOf(error) !== 'Locked')
          throw error
      }
    }
    const { entry, name, account } = about
    return await confirmed(number, {
      website: website.value,
      // An asynchronous retry no longer has the click that a device prompt needs.
      device: needsProof && !pending
        ? about.device
        : undefined,
      entry,
      name,
      account,
    }, () => run(true))
  }

  async function work(run: () => Promise<void>): Promise<void> {
    if (working.value || ended.value)
      return
    working.value = true
    problem.value = undefined
    try {
      await run()
    }
    catch (error) {
      const code = codeOf(error)
      if (code !== 'GivenUp')
        problem.value = () => errorText(code)
    }
    finally {
      working.value = false
    }
  }

  async function give(json: SiteCredentialJSON): Promise<boolean> {
    isAnswering = true
    return await channel.answer(waiting, { type: 'credential', json })
  }

  async function handedOver(number: number): Promise<void> {
    const line = vaults.sync(number)
    if (!line.value)
      return
    const start = Date.now()
    let hasBegun = false
    while (Date.now() - start < UPLOAD_LIMIT && line.value) {
      const { state, isBusy } = line.value
      hasBegun ||= isBusy || state.type === 'waiting'
      if (state.type === 'uploading' || state.type === 'offline' || state.type === 'paused' || (hasBegun && !isBusy && state.type !== 'waiting'))
        return
      await new Promise(resolve => setTimeout(resolve, 30))
    }
  }

  return {
    website,
    topWebsite,
    step,
    working,
    unlocking,
    problem,
    locked,
    passkeys,
    needsDeviceClick,
    existing,
    offers,
    userName,
    hasEarlier,
    opened,
    toBrowser,
    async cancel(): Promise<void> {
      if (!saving.value)
        await end('closed', refuse('NotAllowedError'))
    },
    /** The user has read that there is a passkey already. */
    leaveExisting: () => end('closed', refuse('InvalidStateError')),

    signIn: ({ vault, entry }: FittingPasskey, wants = false) => work(async () => {
      const json = await withUser(vault, wants || entry.locked || entry.sealed.includes('sitePasskey'), {
        device: wants
          ? devices.get(vault)
          : undefined,
        entry: entry.id,
        name: entry.name,
        account: entry.sitePasskey?.userName || entry.account || '',
        credentialId: entry.sitePasskey?.credentialId,
      }, async (isVerified) => {
        if (!await isStillThere())
          throw new VaultError('GivenUp')
        const backup = vaults.views.value.find(view => view.number === vault)?.backup?.state
        return await vaults.run(vault, 'signIn', entry.id, waiting, { isVerified, backedUp: backup === 'fine' || backup === 'synced' })
      })
      if (ended.value)
        return
      const isTaken = await give(json)
      await end(isTaken
        ? 'closed'
        : 'pageGone')
    }),

    create: ({ vault, name, locks, verify = false }: { vault: number, name: string, locks: boolean, verify?: boolean }) => work(async () => {
      if (call.type !== 'create')
        return
      const companion = offers.value?.find(offer => offer.vault.number === vault)?.companion
      const entry: NewPasskeyEntry = {
        name,
        icon: companion?.icon ?? null,
        hue: companion?.hue ?? null,
        locks,
      }
      await withUser(vault, locks || verify, {
        device: devices.get(vault),
        entry: null,
        name,
        account: userName,
      }, async (isVerified) => {
        if (!await isStillThere())
          return
        const isNew = isNewIn(vaults.entries(vault).value)
        saving.value = true
        try {
          await channel.hold(waiting, true)
          const { json } = await vaults.run(vault, 'createSitePasskey', entry, waiting, isVerified)
          const isTaken = await give(json)
          if (isTaken)
            await handedOver(vault)
          await end(isTaken
            ? 'closed'
            : 'savedOnly')
        }
        catch (error) {
          // Its answer got lost, but it can be there. The website gets no other one for it.
          if (codeOf(error) === 'NotKnown' && vaults.entries(vault).value.some(isNew))
            return await end('savedOnly', refuse('NotAllowedError'))
          throw error
        }
        finally {
          saving.value = false
          await channel.hold(waiting, false)
        }
      })
    }),

  }

  /** The passkey of this account that `before` lacks */
  function isNewIn(before: readonly EntryView[]) {
    const ids = new Set(before.map(({ id }) => id))
    return ({ id, sitePasskey }: EntryView): boolean => !ids.has(id) && call.type === 'create'
      && sitePasskey?.rpId === rpId.value && sitePasskey?.userHandle === call.user.id
  }
}

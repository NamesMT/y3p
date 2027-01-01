import type { WaitingCall } from '@local/app/site-passkeys/types'
import type { SiteChannel } from '@local/app/site-passkeys/useSiteCall'
import type { Vaults } from '@local/app/vault/client'
import type { PasskeyWebsite } from '@local/ui'
import { publicSuffixes } from '@local/app/fill/match'
import { fitting, rpIdOf } from '@local/app/site-passkeys/fitting'
import { websiteOf } from '@local/app/site-passkeys/names'
import { coversRpId, websiteAddress } from '@y3p/core'
import { computed, onScopeDispose, ref, shallowRef, watch } from 'vue'
import { isEverywhere } from '../permissions'
import { armTab } from './arming'
import { answer, heldFor, isThere, isWaiting, pageNotice } from './waiting'

/** What the popup says about passkeys and the page behind it. */
type Here = 'signIn' | 'ready' | 'reload' | 'missed' | 'other'

/** Passkeys for the page that is open. The popup is the click that lets y3p take its requests. */
export function useHere(vaults: Pick<Vaults, 'views' | 'entries'>) {
  const tabId = ref<number>()
  /** The website of the page. Its request can also come from a frame in it. */
  const origin = ref<string | null>(null)
  const isPublicSuffix = shallowRef<(name: string) => boolean>(() => true)
  const held = shallowRef<{ waiting: WaitingCall, rpId: string } | null>(null)
  const said = ref<'taken' | 'missed' | null>(null)
  /** y3p was in the page before the popup opened, and it has no request all the same. */
  const wasThere = ref(false)
  const isArmed = ref(false)
  const everywhere = ref(false)
  /** The user has chosen to answer the request here. */
  const answering = shallowRef<WaitingCall | null>(null)

  async function findHeld(): Promise<void> {
    const waiting = tabId.value === undefined
      ? null
      : await heldFor(tabId.value)
    const rpId = waiting && await rpIdOf(waiting.call, waiting.asker.origin, waiting.related)
    if (held.value?.waiting.id !== waiting?.id) {
      held.value = waiting && rpId
        ? { waiting, rpId }
        : null
    }
  }
  async function look(): Promise<void> {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true })
    if (tab?.id === undefined)
      return
    tabId.value = tab.id
    const [enabled, before] = await Promise.all([
      isEverywhere(),
      isThere(tab.id),
    ])
    everywhere.value = enabled
    isArmed.value = await armTab(tab) === 'armed'
    wasThere.value = before
    origin.value = tab.url
      ? websiteAddress(tab.url)
      : null
    if (origin.value)
      isPublicSuffix.value = await publicSuffixes()
    said.value = await pageNotice(tab.id)
    await findHeld()
  }
  look().catch(() => {})

  // A page that loads again asks again, and one that goes away takes its request along.
  function onChanged(changes: Record<string, unknown>) {
    if (Object.keys(changes).some(name => name.startsWith('site-call-')))
      findHeld().catch(() => {})
  }
  chrome.storage.session.onChanged.addListener(onChanged)
  onScopeDispose(() => chrome.storage.session.onChanged.removeListener(onChanged))

  const open = computed(() => vaults.views.value.filter(({ open, removed }) => open && !removed).map(({ number }) => ({
    number,
    entries: vaults.entries(number).value,
  })))
  const canSignIn = computed(() => {
    const { waiting, rpId } = held.value ?? {}
    return waiting?.call.type === 'get'
      && open.value.some(({ entries }) => fitting(entries, waiting.call as Extract<WaitingCall['call'], { type: 'get' }>, rpId!).length > 0)
  })
  /** Of each open vault: the entries with a passkey that the page itself could ask for */
  const matching = computed(() => {
    const here = origin.value
    return new Map(open.value.map(({ number, entries }) => [
      number,
      entries.filter(({ sitePasskey, inTrashSince }) => inTrashSince === null && sitePasskey && !sitePasskey.isUnknown
        && here && coversRpId(sitePasskey.rpId, here, isPublicSuffix.value)).map(({ id }) => id),
    ]))
  })
  const state = computed((): Here | null => {
    if (said.value === 'missed')
      return 'missed'
    const hasOne = [
      ...matching.value.values(),
    ].some(({ length }) => length)
    if (said.value === 'taken') {
      return hasOne || canSignIn.value
        ? 'other'
        : null
    }
    if (canSignIn.value)
      return 'signIn'
    if (!hasOne || !isArmed.value || (everywhere.value && wasThere.value))
      return null
    return wasThere.value && !import.meta.env.FIREFOX
      ? 'reload'
      : 'ready'
  })

  /** Another one for each state and request. What the user clicks then starts anew, and ignores a click that was meant for what stood there before. */
  const key = computed(() => `${state.value}-${held.value?.waiting.id ?? ''}`)

  const website = shallowRef<PasskeyWebsite | null>(null)
  watch(() => {
    const request = state.value === 'signIn'
      ? held.value?.waiting
      : null
    return { address: request?.asker.origin ?? origin.value, related: request?.related }
  }, async ({ address, related }, _, onCleanup) => {
    let isLate = false
    onCleanup(() => isLate = true)
    const found = address
      ? await websiteOf(address, related?.rpId)
      : null
    if (!isLate)
      website.value = found
  }, { immediate: true })

  const channel: SiteChannel = {
    // The browser has its own beside this, and the page goes on waiting. So only a passkey is an answer.
    answer: (waiting, given) => given.type === 'credential'
      ? answer(waiting, given).then((isTaken) => {
          if (isTaken)
            close()
          return isTaken
        })
      : Promise.resolve(true),
    isWaiting,
    hold: () => Promise.resolve(),
    close: () => answering.value = null,
  }

  return {
    origin,
    website,
    state,
    key,
    matching,
    answering,
    channel,
    signIn(): void {
      answering.value = held.value?.waiting ?? null
    },
    async reload(): Promise<void> {
      wasThere.value = false
      await chrome.tabs.reload(tabId.value!)
    },
  }
}

import type { CloudType } from '@local/ui'
import type { UploadJob } from './sync/handover'

// All that the apps do in different ways. Each app gives its own before anything else, with `usePlatform`. Workers of
// a page have none: they ask the page.

/** Values by name. What it takes and gives are copies. */
export interface Values {
  /** `null`: all of them */
  get: <T = Record<string, unknown>>(names: string | string[] | null) => Promise<T>
  /** All of them or none */
  set: (values: object) => Promise<void>
  remove: (names: string | string[]) => Promise<void>
  /** Also tells a page of its own changes. Gives what ends it. */
  watch: (changed: (changes: Record<string, { newValue?: unknown }>) => void) => () => void
}

/** `brief`: a window that closes at once, because nobody is asked anything in it. Only on a website. */
export type SignInWay = 'hidden' | 'brief' | 'window'

export interface Platform {
  /**
   * Whether nothing runs beside the pages. Then each page has its own `session`, and finds out by itself that the
   * computer was asleep, that the user is away, or that another page has locked a vault: see `openVaults`.
   */
  isWebsite: boolean
  /**
   * On this device, outside the database of the vaults: settings, marks, tries, the last sync. Never a secret, unless it
   * is sealed with the key of a vault.
   */
  local: Values
  /**
   * Only in memory: the keys of open vaults, logins, and what this run of the browser knows. Whoever shares it opens
   * the vaults that another page has opened. If each page has its own, each one unlocks for itself, and a reload
   * locks and counts as a new start of the browser.
   */
  session: Values
  /** `import`: one that loads its WebAssembly, or gets it as a `GivenModule`. */
  startWorker: (name: 'vault' | 'import') => Worker
  /** For requests to the host of an address. */
  permissions: {
    has: (address: string) => Promise<boolean>
    /** Only in the handler of a click, before anything is waited for. */
    ask: (address: string) => Promise<boolean>
    /** Gives back all others. */
    keep: (addresses: string[]) => Promise<void>
    /** Where the browser has a question of its own for that: whether data may still go to any storage. */
    maySend?: () => Promise<boolean>
  }
  signIn: {
    /** The ids of y3p at Google and Microsoft. Without one, nothing of that service is offered. */
    clients: Partial<Record<CloudType, string>>
    /** On the web, reserve the window in the click. Gives back what closes an unused window. */
    prepare?: () => () => void
    /** While waiting for a window whose closing the browser cannot report. */
    readonly cancel?: () => void
    /** Where they send their answer. */
    returnAddress: (type: CloudType) => string
    /**
     * Shows their page, and gives the address with the answer. `null`: the user closed it, or it needs the user and
     * `way` is not `window`. It throws if the page could not be loaded, or `brief` came while the user signs in.
     */
    visit: (address: string, way: SignInWay) => Promise<string | null>
  }
  /** Whether passkeys can unlock a vault. Firefox has none for an extension, and closes its popup. */
  canUsePasskeys: boolean
  /** The clipboard is emptied at this time, and then `clipboardCleared` is set: see `ClipboardPlan`. `null`: not at all. */
  clearClipboardAt: (time: number | null) => Promise<void>
  /** Shows `licenses.txt` of the build. */
  openLicenses: () => void
  /** A website of an entry, in a new tab. Only in the click on it. */
  openWebsite: (address: string) => void
  /**
   * Has a file sent by somebody who lives longer than this page. `false`: nobody took it. `done`: it is over, whatever
   * came of it. `null` for a page that does not close at any moment: that sends its files itself.
   */
  handOver: ((job: UploadJob, done: () => void) => Promise<boolean>) | null
}

// eslint-disable-next-line import/no-mutable-exports
export let platform: Platform

/** A background worker has only the values, and uses nothing here that needs more. */
export function usePlatform(given: Pick<Platform, 'local' | 'session'> & Partial<Platform>): void {
  platform = given as Platform
}

/** One of `platform.local`, for all pages. `fallback`: until it is set. */
export function localValue<T>(name: string, fallback: T) {
  return {
    fallback,
    async getValue(): Promise<T> {
      const { [name]: value } = await platform.local.get<Record<string, T>>(name)
      return value ?? fallback
    },
    setValue: (value: T) => platform.local.set({ [name]: value }),
    watch: (changed: (value: T) => void) => platform.local.watch(({ [name]: change }) => {
      if (change)
        changed(change.newValue as T | undefined ?? fallback)
    }),
  }
}

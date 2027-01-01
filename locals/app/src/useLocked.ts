import type { PasskeyWebsite } from '@local/ui'
import type { Unsealed } from './keys/lock'
import type { Passkey, PasskeyAnswer } from './passkey'
import type { ReadOnlyPreview } from './useBackup'
import type { UnlockAnswer, Vaults } from './vault/client-types'
import type { FromPasskey, Typed } from './vault/protocol'
import { t } from '@local/locales'
import { addedText, removedText, toast, vaultName } from '@local/ui'
import { toUtf8 } from '@y3p/core'
import { onScopeDispose, ref, shallowRef, watch } from 'vue'
import { triesText } from './page/backup/texts'
import { askPasskey, hasPasskeys } from './passkey'
import { companions } from './site-passkeys/fitting'
import { toastOf } from './toast'
import { untilLocked } from './vault/locked'
import { codeOf, VaultError, wipe } from './vault/protocol'
import { errorText, unlockText } from './vault/texts'

/** What `Locked.vue` shows */
export interface Question {
  /** Another one for each question: what was typed for one never stays for the next. */
  turn: number
  type: 'ask' | 'lock' | 'remove'
  /** `null`: for all of the vault */
  entry: string | null
  /** Of the entry. Empty if it has none. */
  name: string
  /** The vault, or `null` for a backup that is only shown */
  number: number | null
  vaultName: string
  host?: string
  /** It wants a passkey, and the user confirms that it is them */
  website?: PasskeyWebsite
  account?: string
  count?: number
  hasPasskey: boolean
  canUseKit: boolean
  /** For a backup, which nothing else opens */
  onlyKit?: 'normal' | 'strict'
  /** Before locking: it has the passkey of a website. */
  hasSitePasskey?: boolean
  /** What else the account has that is not locked */
  companion?: 'passkey' | 'password'
}

type SiteApproval = Pick<Question, 'entry' | 'name'> & { website: PasskeyWebsite, account: string, device?: Passkey }

type About = Pick<Question, 'type' | 'entry' | 'name' | 'host' | 'count' | 'number'> & Partial<Question> & { device?: Passkey }

/** A key in the vault worker, from the moment when the user gives what opens it */
interface Key {
  id: string
  /** The vault, or `null` for a backup that is only shown */
  number: number | null
  open: (given: Typed | FromPasskey) => Promise<UnlockAnswer>
  close: () => Promise<unknown>
  /** Comes when nobody can use it any more */
  signal?: AbortSignal
}

export interface ForEntry {
  entry: string
  /** The address of the page, if a secret is filled there */
  host?: string
  /** A form or a page that keeps the key until `letGo` */
  keeps?: object
}

/** In milliseconds */
const FOCUS_LIMIT = 1000

/** The question of the browser about a passkey can still have the focus for a moment, and then nothing is copied. */
async function focused(): Promise<void> {
  if (document.hasFocus())
    return
  await new Promise<void>((resolve) => {
    const timer = setTimeout(done, FOCUS_LIMIT)
    function done() {
      clearTimeout(timer)
      removeEventListener('focus', done)
      resolve()
    }
    addEventListener('focus', done)
  })
}

/**
 * The extra lock of entries: `spec/lock.md`. One per page. It asks for the master password, the kit or the passkey
 * whenever something needs a key that the vault worker does not have, one question at a time. Whoever does not answer gets
 * the error `GivenUp`, about which nothing is said. So does everybody when the vault locks.
 */
export function useLocked(vaults: Pick<Vaults, 'views' | 'entries' | 'kit' | 'passkey' | 'run' | 'openEntry' | 'closeEntry' | 'openAll' | 'closeAll' | 'holdsAll'>) {
  const question = shallowRef<Question | null>(null)
  const working = ref(false)
  /** The answer was right, and the entry is being changed: nobody can cancel that any more. */
  const changing = ref(false)
  /** Why what the user gave did not open it. A function, so that it follows the language. */
  const wrong = shallowRef<() => string>()
  /** Why the rest did not work, although it was right */
  const failed = shallowRef<() => string>()
  /** Whether the rest of the account gets the extra lock too */
  const lockTogether = ref(true)
  /** After an entry was locked */
  const result = shallowRef<Unsealed | null>(null)

  let turn = 0
  let asked: { key: Key, owner?: object, use?: () => Promise<void>, end: (isRight: boolean) => void } | null = null
  let passkey: Passkey | null = null
  /** Ends the question of the browser. */
  let asking = new AbortController()
  /** The last try, also if nobody waits for it any more */
  let trying: Promise<void> = Promise.resolve()

  function end(isRight = false): void {
    const before = asked
    asked = null
    asking.abort()
    question.value = null
    working.value = changing.value = false
    wrong.value = failed.value = undefined
    result.value = null
    before?.end(isRight)
  }
  onScopeDispose(end)

  /** By key: the forms, pages and actions that need it. It goes with the last of them. */
  const holdings = new Map<string, { key: Key, owners: Set<object>, isOpen: boolean }>()
  function take(key: Key, owner: object): void {
    const holding = holdings.get(key.id) ?? {
      key,
      owners: new Set(),
      isOpen: false,
    }
    holding.owners.add(owner)
    holdings.set(key.id, holding)
  }
  function letGo(owner: object): void {
    for (const [id, { key, owners, isOpen }] of [...holdings]) {
      if (!owners.delete(owner) || owners.size)
        continue
      holdings.delete(id)
      if (isOpen)
        void key.close().catch(() => {})
    }
    if (asked?.owner === owner)
      end()
  }
  /** One that nobody holds */
  async function closeUnheld(key: Key): Promise<void> {
    if (!holdings.get(key.id)?.isOpen)
      await key.close().catch(() => {})
  }
  // A locked vault has no keys, and the forms and pages of it are gone.
  watch(vaults.views, (views) => {
    for (const [id, { key }] of [...holdings]) {
      if (key.number !== null && !views.some(({ number, open }) => number === key.number && open))
        holdings.delete(id)
    }
  }, { flush: 'sync' })

  const find = (number: number, entry: string) => vaults.entries(number).value.find(({ id }) => id === entry)
  const nameIn = (number: number, entry: string) => find(number, entry)?.name ?? ''

  /**
   * Resolves when the key is there. `use` runs before that, while the question still stands. It ends if its `owner` lets go.
   * `made`: nothing is asked, only said.
   */
  async function ask({ device, ...about }: About, key: Key, { owner, use, made }: { owner?: object, use?: () => Promise<void>, made?: Unsealed } = {}): Promise<void> {
    end()
    const { promise, resolve, reject } = Promise.withResolvers<void>()
    const { number } = about
    const stop = number === null
      ? new AbortController()
      : untilLocked(vaults, number)
    const mine = asked = {
      key,
      owner,
      use,
      end(isRight: boolean) {
        stop.abort()
        if (isRight)
          resolve()
        else
          reject(new VaultError('GivenUp'))
      },
    }
    const gone = AbortSignal.any([
      stop.signal,
      ...key.signal
        ? [key.signal]
        : [],
    ])
    const lost = () => void (asked === mine && end())
    gone.addEventListener('abort', lost)
    if (gone.aborted)
      lost()

    const view = vaults.views.value.find(vault => vault.number === number)
    // Before the click that needs it: nothing may be waited for then.
    const found = device ?? (!made && number !== null && view?.hasPasskey && hasPasskeys()
      ? await vaults.passkey(number).catch(() => null)
      : null)
    if (asked === mine) {
      passkey = found
      result.value = made ?? null
      const show = () => {
        if (asked !== mine)
          return
        question.value = {
          vaultName: view
            ? vaultName(view)
            : '',
          canUseKit: number !== null && vaults.kit(number).value?.kind === 'normal',
          ...about,
          hasPasskey: !!found,
          turn: ++turn,
        }
      }
      if (device)
        void withPasskey().then(show)
      else
        show()
    }
    return await promise
  }

  async function answer(how: 'normal' | 'strict' | 'passkey' | null, get: () => PasskeyAnswer<Typed | FromPasskey> | Promise<PasskeyAnswer<Typed | FromPasskey>>): Promise<void> {
    const mine = asked
    if (!mine || working.value)
      return
    working.value = true
    wrong.value = failed.value = undefined
    const before = trying
    const { promise, resolve } = Promise.withResolvers<void>()
    trying = promise
    const say = (text: () => string) => void (asked === mine && (wrong.value = text))
    try {
      const given = await get()
      // One that was given up still closes the key, which can be the same.
      await before
      if (typeof given === 'string') {
        return say(() => given === 'none'
          ? t('keys.passkeyNone')
          : unlockText('WrongCredential', 'passkey'))
      }
      if (asked !== mine)
        return wipe(given)
      const answered = await mine.key.open(given)
      if (answered.type !== 'right') {
        return say(() => how && answered.type === 'wrong'
          ? unlockText('WrongCredential', how)
          : triesText(answered))
      }
      if (asked !== mine)
        return await closeUnheld(mine.key)
      if (!mine.use) {
        const holding = holdings.get(mine.key.id)
        if (holding)
          holding.isOpen = true
        return end(true)
      }
      changing.value = true
      try {
        await mine.use()
      }
      catch (error) {
        if (asked === mine)
          failed.value = () => errorText(codeOf(error))
      }
      finally {
        await closeUnheld(mine.key)
      }
    }
    catch (error) {
      // The worker can have it all the same.
      await closeUnheld(mine.key)
      say(() => unlockText(codeOf(error), how))
    }
    finally {
      resolve()
      if (asked === mine)
        working.value = changing.value = false
    }
  }

  /** Only in the handler of a click: browsers want that. */
  function withPasskey() {
    return answer('passkey', async () => {
      asking.abort()
      const { signal } = asking = new AbortController()
      const secret = await askPasskey(passkey!, signal, 'lock')
      await focused()
      return typeof secret === 'string'
        ? secret
        : { passkey: secret }
    })
  }

  const keyOf = (number: number, entry: string): Key => ({
    id: `${number}/${entry}`,
    number,
    open: given => vaults.openEntry(number, entry, given),
    close: () => vaults.closeEntry(number, entry),
  })

  const keyOfAll = (number: number): Key => ({
    id: String(number),
    number,
    open: given => vaults.openAll(number, given),
    close: () => vaults.closeAll(number),
  })

  /** `missing` gives what to ask for after `run` threw `Locked`. */
  async function opened<T>(run: () => Promise<T>, keys: Key[], about: (key: Key) => About, { keeps, asksFirst = false, missing = () => keys }: { keeps?: object, /** `always`: also for a key that is there */ asksFirst?: boolean | 'always', missing?: () => Key[] } = {}): Promise<T> {
    const owner = keeps ?? {}
    const isNew = !keys.some(({ id }) => holdings.get(id)?.owners.has(owner))
    let isDone = false
    keys.forEach(key => take(key, owner))
    async function askFor(keys: Key[]): Promise<void> {
      for (const key of keys) {
        // It let go meanwhile, or the vault is locked.
        if (!holdings.get(key.id)?.owners.has(owner))
          throw new VaultError('GivenUp')
        await ask(about(key), key, { owner })
      }
    }
    try {
      if (asksFirst) {
        await askFor(asksFirst === 'always'
          ? keys
          : missing())
      }
      for (;;) {
        try {
          const given = await run()
          isDone = true
          return given
        }
        catch (error) {
          const needed = codeOf(error) === 'Locked'
            ? missing()
            : []
          if (!needed.length)
            throw error
          await askFor(needed)
        }
      }
    }
    finally {
      if (!keeps || (isNew && !isDone))
        letGo(owner)
    }
  }

  return {
    question,
    working,
    changing,
    wrong,
    failed,
    result,
    lockTogether,

    /**
     * For the request of a website for a passkey. It always asks, so the answer is about this request, and `run` has the key of
     * all entries.
     */
    confirmed: <T>(number: number, approval: SiteApproval, run: () => Promise<T>): Promise<T> => {
      let first = true
      return opened(run, [
        keyOfAll(number),
      ], () => {
        const device = first ? approval.device : undefined
        first = false
        return {
          type: 'ask',
          ...approval,
          number,
          device,
        }
      }, { asksFirst: 'always' })
    },

    /**
     * Runs it, and if it throws `Locked`, once more with the key of this entry. That goes right after it, or with the last
     * one that `keeps` it. Whoever got nothing the first time keeps nothing.
     */
    withKey: <T>(number: number, { entry, host, keeps }: ForEntry, run: () => Promise<T>): Promise<T> => opened(run, [
      keyOf(number, entry),
    ], () => ({
      type: 'ask',
      entry,
      name: nameIn(number, entry),
      host,
      number,
    }), { keeps }),

    /**
     * The same for something that needs the keys of all entries of these vaults. `entry`, of the first one: if it is about
     * one only. `asksFirst`: it takes long, and needs the keys for everything that is locked.
     */
    withAll<T>(numbers: number[], { entry, keeps, asksFirst }: { entry?: string, keeps?: object, asksFirst?: boolean }, run: () => Promise<T>): Promise<T> {
      const countIn = (number: number) => vaults.entries(number).value.filter(({ locked, sealed }) => locked || sealed.length).length
      const keys = numbers.map(keyOfAll)
      return opened(run, keys, ({ number }) => ({
        type: 'ask',
        entry: entry ?? null,
        name: entry
          ? nameIn(numbers[0]!, entry)
          : '',
        // Also only an earlier version can have it, or the other side of a comparison.
        count: entry
          ? undefined
          : Math.max(1, countIn(number!)),
        number,
      }), {
        keeps,
        asksFirst: asksFirst && numbers.some(countIn),
        missing: () => keys.filter(({ number }) => !vaults.holdsAll(number!)),
      })
    },

    /** For a backup that is only shown: with its kit. */
    withBackup: <T>(preview: ReadOnlyPreview, onlyKit: 'normal' | 'strict', entry: string | null, run: () => Promise<T>): Promise<T> => {
      const { entries, vault, signal } = preview
      return opened(run, [
        {
          id: 'backup',
          number: null,
          open: given => preview.openBackupLock(given as Typed),
          close: () => preview.closeBackupLock(),
          signal,
        },
      ], () => ({
        type: 'ask',
        entry,
        name: entries.find(({ id }) => id === entry)?.name ?? '',
        count: entry === null
          ? Math.max(1, entries.filter(({ locked, sealed }) => locked || sealed.length).length)
          : undefined,
        number: null,
        vaultName: vault,
        onlyKit,
      }))
    },

    /** This form or page is gone, or needs no key any more. If it is asking for one, the question goes too. */
    letGo,

    /** Puts the extra lock on an entry, and offers that for the passkey or the password of the same account. */
    async lock(number: number, entry: string): Promise<void> {
      const found = find(number, entry)
      const others = found
        ? (await companions(vaults.entries(number).value, found)).filter(({ locked, canEdit }) => !locked && canEdit)
        : []
      lockTogether.value = true
      await ask({
        type: 'lock',
        entry,
        name: nameIn(number, entry),
        number,
        hasSitePasskey: !!found?.sitePasskey,
        ...others.length && {
          companion: others.some(other => other.sitePasskey && !other.hasPassword)
            ? 'passkey' as const
            : 'password' as const,
        },
      }, others.length
        ? keyOfAll(number)
        : keyOf(number, entry), {
        async use() {
          const mine = asked
          const made = await vaults.run(number, 'lockEntry', entry, lockTogether.value
            ? others.map(({ id }) => id)
            : [])
          if (asked === mine)
            result.value = made
        },
      }).catch(() => {})
    },

    /** What another device brought without the lock */
    async lockRest(number: number, entry: string): Promise<void> {
      const name = nameIn(number, entry)
      try {
        const unsealed = await this.withKey(number, { entry }, () => vaults.run(number, 'lockEntry', entry))
        // `done` says it otherwise.
        if (unsealed.unsealedCopies)
          this.tell(number, entry, unsealed)
        else
          toastOf(vaults, [number], addedText(name))
      }
      catch (error) {
        const code = codeOf(error)
        if (code !== 'GivenUp')
          toast(errorText(code))
      }
    },

    /** For good */
    unlock(number: number, entry: string): void {
      const name = nameIn(number, entry)
      void ask({
        type: 'remove',
        entry,
        name,
        number,
      }, keyOf(number, entry), {
        async use() {
          const mine = asked
          await vaults.run(number, 'unlockEntry', entry)
          if (asked === mine)
            end(true)
          toastOf(vaults, [number], removedText(name))
        },
      }).catch(() => {})
    },

    /** Whether a secret in it was changed on two devices: then its lock stays until the user has picked one. */
    hasConflict: ({ number, entry }: Question): boolean => number !== null && !!entry && !!find(number, entry)?.conflicts.length,

    /** After a save that locked something: earlier copies on this device can still have it without the lock. */
    tell(number: number, entry: string | null, unsealed: Unsealed | null | undefined): void {
      if (!unsealed?.unsealedCopies)
        return
      void ask({
        type: 'lock',
        entry,
        name: entry
          ? nameIn(number, entry)
          : '',
        number,
      }, {
        id: '',
        number,
        open: () => Promise.reject(new VaultError('Unknown')),
        close: () => Promise.resolve(),
      }, { made: unsealed }).catch(() => {})
    },

    async deleteCopies(): Promise<void> {
      const mine = asked
      const { number } = question.value!
      const { unsealedCopies, copies } = result.value!
      working.value = true
      failed.value = undefined
      try {
        await vaults.run(number!, 'deleteCopies', copies)
        if (asked === mine)
          result.value = { unsealedCopies: unsealedCopies - copies.length, copies: [] }
      }
      catch (error) {
        if (asked === mine)
          failed.value = () => errorText(codeOf(error))
      }
      finally {
        if (asked === mine)
          working.value = false
      }
    },

    /** The user has read what there is to know after locking. */
    done(): void {
      const { number, name } = question.value!
      end(true)
      toastOf(vaults, [number!], addedText(name))
    },

    withPassword: (password: string) => answer(null, () => ({
      password: toUtf8(password),
    })),
    /** `password`: of a strict kit */
    withKit: (code: string, password?: string) => answer(password === undefined
      ? 'normal'
      : 'strict', () => ({
      kit: toUtf8(code),
      ...password !== undefined && {
        password: toUtf8(password),
      },
    })),
    withPasskey,
    giveUp(): void {
      if (!changing.value)
        end()
    },
  }
}

export type Locked = ReturnType<typeof useLocked>

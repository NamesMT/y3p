import type { Unsealed } from './keys/lock'
import type { Passkey, PasskeyAnswer } from './passkey'
import type { ReadOnlyPreview } from './useBackup'
import type { UnlockAnswer, Vaults } from './vault/client-types'
import type { FromPasskey, Typed } from './vault/protocol'
import { t } from '@local/locales'
import { addedText, removedText, toast, vaultName } from '@local/ui'
import { toUtf8 } from '@y3p/core'
import { onScopeDispose, ref, shallowRef } from 'vue'
import { triesText } from './page/backup/texts'
import { askPasskey, hasPasskeys } from './passkey'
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
  count?: number
  hasPasskey: boolean
  canUseKit: boolean
  /** For a backup, which nothing else opens */
  onlyKit?: 'normal' | 'strict'
}

type About = Pick<Question, 'type' | 'entry' | 'name' | 'host' | 'count' | 'number'> & Partial<Question>

/** A key in the vault worker, from the moment when the user gives what opens it */
export interface Key {
  open: (given: Typed | FromPasskey) => Promise<UnlockAnswer>
  close: () => Promise<unknown>
  /** Comes when nobody can use it any more */
  signal?: AbortSignal
}

export interface ForEntry {
  entry: string
  /** The address of the page, if a secret is filled there */
  host?: string
  /** For a form, or a page about the entry: whoever asks closes the key, unless `run` fails. */
  keeps?: boolean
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
  /** Why what the user gave did not open it. A function, so that it follows the language. */
  const wrong = shallowRef<() => string>()
  /** Why the rest did not work, although it was right */
  const failed = shallowRef<() => string>()
  /** After an entry was locked */
  const result = shallowRef<Unsealed | null>(null)

  let turn = 0
  let asked: { key: Key, use?: () => Promise<void>, end: (isRight: boolean) => void } | null = null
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
    working.value = false
    wrong.value = failed.value = undefined
    result.value = null
    before?.end(isRight)
  }
  onScopeDispose(end)

  const find = (number: number, entry: string) => vaults.entries(number).value.find(({ id }) => id === entry)
  const nameIn = (number: number, entry: string) => find(number, entry)?.name ?? ''

  /** Resolves when the key is there. `use` runs before that, while the question still stands. */
  async function ask(about: About, key: Key, use?: () => Promise<void>): Promise<void> {
    end()
    const { promise, resolve, reject } = Promise.withResolvers<void>()
    const { number } = about
    const stop = number === null
      ? new AbortController()
      : untilLocked(vaults, number)
    const mine = asked = {
      key,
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
    const found = number !== null && view?.hasPasskey && hasPasskeys()
      ? await vaults.passkey(number).catch(() => null)
      : null
    if (asked === mine) {
      passkey = found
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
        return void await mine.key.close().catch(() => {})
      if (!mine.use)
        return end(true)
      try {
        await mine.use()
      }
      catch (error) {
        if (asked === mine)
          failed.value = () => errorText(codeOf(error))
      }
      finally {
        await mine.key.close().catch(() => {})
      }
    }
    catch (error) {
      say(() => unlockText(codeOf(error), how))
    }
    finally {
      resolve()
      if (asked === mine)
        working.value = false
    }
  }

  const keyOf = (number: number, entry: string): Key => ({
    open: given => vaults.openEntry(number, entry, given),
    close: () => vaults.closeEntry(number, entry),
  })

  /** `asks` gives `false` if there is nothing to ask for. */
  async function opened<T>(run: () => Promise<T>, asks: () => Promise<boolean>, close: () => void, { keeps = false, asksFirst = false } = {}): Promise<T> {
    let hasAsked = false
    let isDone = false
    try {
      if (asksFirst) {
        hasAsked = true
        await asks()
      }
      for (;;) {
        try {
          const given = await run()
          isDone = true
          return given
        }
        catch (error) {
          if (codeOf(error) !== 'Locked')
            throw error
          hasAsked = true
          if (!await asks())
            throw error
        }
      }
    }
    finally {
      if (hasAsked && !(keeps && isDone))
        close()
    }
  }

  return {
    question,
    working,
    wrong,
    failed,
    result,

    /** Runs it, and if it throws `Locked`, once more with the key of this entry, which goes right after it. */
    withKey: <T>(number: number, { entry, host, keeps }: ForEntry, run: () => Promise<T>): Promise<T> => {
      const key = keyOf(number, entry)
      return opened(run, async () => {
        await ask({
          type: 'ask',
          entry,
          name: nameIn(number, entry),
          host,
          number,
        }, key)
        return true
      }, () => void key.close().catch(() => {}), { keeps })
    },

    /**
     * The same for something that needs the keys of all entries of these vaults. `entry`, of the first one: if it is about
     * one only. `asksFirst`: it takes long, and needs the keys for everything that is locked.
     */
    withAll<T>(numbers: number[], { entry, keeps, asksFirst }: { entry?: string, keeps?: boolean, asksFirst?: boolean }, run: () => Promise<T>): Promise<T> {
      const countIn = (number: number) => vaults.entries(number).value.filter(({ locked, sealed }) => locked || sealed.length).length
      return opened(run, async () => {
        const missing = numbers.filter(number => !vaults.holdsAll(number))
        for (const number of missing) {
          await ask({
            type: 'ask',
            entry: entry ?? null,
            name: entry
              ? nameIn(numbers[0]!, entry)
              : '',
            // Also only an earlier version can have it, or the other side of a comparison.
            count: entry
              ? undefined
              : Math.max(1, countIn(number)),
            number,
          }, {
            open: given => vaults.openAll(number, given),
            close: () => vaults.closeAll(number),
          })
        }
        return missing.length > 0
      }, () => numbers.forEach(number => void vaults.closeAll(number).catch(() => {})), {
        keeps,
        asksFirst: asksFirst && numbers.some(countIn),
      })
    },

    /** For a backup that is only shown: with its kit. */
    withBackup: <T>(preview: ReadOnlyPreview, onlyKit: 'normal' | 'strict', entry: string | null, run: () => Promise<T>): Promise<T> => {
      const { entries, vault, signal } = preview
      const close = () => preview.closeBackupLock()
      return opened(run, async () => {
        await ask({
          type: 'ask',
          entry,
          name: entries.find(({ id }) => id === entry)?.name ?? '',
          count: entry === null
            ? Math.max(1, entries.filter(({ locked, sealed }) => locked || sealed.length).length)
            : undefined,
          number: null,
          vaultName: vault,
          onlyKit,
        }, {
          open: given => preview.openBackupLock(given as Typed),
          close,
          signal,
        })
        return true
      }, () => void close().catch(() => {}))
    },

    /** Puts the extra lock on an entry. */
    lock(number: number, entry: string): void {
      void ask({
        type: 'lock',
        entry,
        name: nameIn(number, entry),
        number,
      }, keyOf(number, entry), async () => {
        const mine = asked
        const made = await vaults.run(number, 'lockEntry', entry)
        if (asked === mine)
          result.value = made
      }).catch(() => {})
    },

    /** What another device brought without the lock */
    async lockRest(number: number, entry: string): Promise<void> {
      const name = nameIn(number, entry)
      try {
        const unsealed = await this.withKey(number, { entry }, () => vaults.run(number, 'lockEntry', entry))
        toastOf(vaults, [number], addedText(name))
        this.tell(number, entry, unsealed)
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
      }, keyOf(number, entry), async () => {
        const mine = asked
        await vaults.run(number, 'unlockEntry', entry)
        if (asked === mine)
          end(true)
        toastOf(vaults, [number], removedText(name))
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
        open: () => Promise.reject(new VaultError('Unknown')),
        close: () => Promise.resolve(),
      }).catch(() => {})
      result.value = unsealed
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
    /** Only in the handler of a click: browsers want that. */
    withPasskey: () => answer('passkey', async () => {
      asking.abort()
      const { signal } = asking = new AbortController()
      const secret = await askPasskey(passkey!, signal, 'lock')
      await focused()
      return typeof secret === 'string'
        ? secret
        : { passkey: secret }
    }),
    giveUp: () => end(),
  }
}

export type Locked = ReturnType<typeof useLocked>

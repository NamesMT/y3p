import type { Vaults } from '../vault/client'
import type { Typed } from '../vault/protocol'
import { toUtf8 } from '@y3p/core'
import { triesText } from '../page/backup/texts'
import { wipe } from '../vault/protocol'

/**
 * The master password that the user typed for one task, such as a new kit or another storage. The core asks for it
 * each time, and the user types it once. Whoever ends the task calls `forget`, also when the vault locks.
 */
export interface Asked {
  has: (number: number) => boolean
  hold: (number: number, password: string) => void
  /** Gives what to say, or `null` if it is right. */
  check: (number: number, password: string) => Promise<(() => string) | null>
  /** A copy, which the call wipes */
  typed: (number: number) => Typed
  forget: () => void
}

export function asked(vaults: Pick<Vaults, 'checkPassword'>): Asked {
  let held: { number: number, password: Uint8Array } | null = null
  function forget(): void {
    wipe(held)
    held = null
  }
  function hold(number: number, password: string): void {
    forget()
    held = {
      number,
      password: toUtf8(password),
    }
  }
  return {
    has: number => held?.number === number,
    hold,
    forget,
    async check(number, password) {
      const answer = await vaults.checkPassword(number, toUtf8(password))
      return answer.type === 'right'
        ? null
        : () => triesText(answer)
    },
    // Without one, the core refuses the empty password.
    typed: number => ({
      password: held?.number === number
        ? held.password.slice()
        : new Uint8Array(),
    }),
  }
}

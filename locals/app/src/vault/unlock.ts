import type { ClockReport, Core, Credential, Vault } from '@y3p/core'
import type { Row } from '../store/second'

export const CLOCK: ClockReport = { storageMs: null, jumpedMs: 0n }

/** `ahead`: how far the clock of the storage was ahead of this one, in milliseconds, when it answered last. */
export function clockWith(ahead: number | null | undefined): ClockReport {
  return typeof ahead === 'number'
    ? {
        ...CLOCK,
        storageMs: BigInt(Math.max(0, Date.now() + ahead)),
      }
    : CLOCK
}

/** Opens what is saved. */
export function unlock(core: Core, row: Row, credential: Credential): Vault {
  const { vaultId, deviceId } = row
  return core.unlock({
    saved: row,
    vaultId,
    deviceId,
    credential,
    clock: clockWith(row.sync?.ahead),
  })
}

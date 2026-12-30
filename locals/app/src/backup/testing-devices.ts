import type { Core, Saved, Vault } from '@y3p/core'
import { CLOCK } from '../vault/unlock'

// Without Node, because pages of the browser tests use it too.

/** Lets another device join, and removes it again. `saved`: what is saved of the vault. */
export function addAndRemove(core: Core, vault: Vault, saved: Saved | null, deviceName: string): void {
  const other = core.restoreBackup({
    file: (saved ?? vault.seal(null)).file,
    credential: {
      type: 'sessionKey',
      key: vault.sessionKey(),
    },
    deviceName,
    clock: CLOCK,
  }).vault
  const device = other.device()
  const { file: bytes } = other.seal(null)
  vault.finishRound(vault.prepareRound([
    { device, bytes },
  ], null), saved)
  vault.removeDevice(device, bytes)
}

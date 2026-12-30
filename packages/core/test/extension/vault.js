// The test puts the built package here.
// eslint-disable-next-line antfu/no-import-dist
import { loadCore, toUtf8 } from './dist/index.js'

/** Makes a vault, saves it, opens it again with the password, and gives what is in it. */
export async function useVault() {
  const core = await loadCore()
  const clock = { storageMs: null, jumpedMs: 0n }
  const password = toUtf8('horse-battery')
  const { vault } = core.createVault({
    password,
    setting: 'standard',
    vaultName: 'Home',
    deviceName: 'Laptop',
    kit: 'normal',
    clock,
  })
  const id = vault.addEntry('password', [
    {
      type: 'password',
      value: toUtf8('a secret'),
    },
  ])
  const saved = vault.seal(null)
  vault.confirmSaved(saved)
  const credential = {
    type: 'password',
    password,
    secretKey: vault.secretKey(),
  }
  const place = {
    saved,
    vaultId: vault.id(),
    deviceId: vault.device(),
  }
  vault.lock()

  const opened = core.unlock({ ...place, credential, clock })
  const [{ value }] = opened.reveal(id, 'password')
  const result = {
    name: opened.name(),
    value,
  }
  opened.lock()
  return result
}

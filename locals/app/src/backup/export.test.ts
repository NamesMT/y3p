import type { Vaults } from '../vault/client'
import { expect, it, vi } from 'vitest'
import { VaultError, wipe } from '../vault/protocol'
import { checkDownload } from './export'

const bytes = Uint8Array.of(1, 2, 3)
const written = {
  file: bytes,
  device: 'a1',
  kitId: 'ABCD',
  passwordSet: 1,
  entries: 1,
}
function vaults(run = vi.fn(async (..._: unknown[]) => {})) {
  return {
    run,
    page: { run } as unknown as Vaults,
  }
}

it('counts a download only if the user chose that file, and it is whole', async () => {
  const { run, page } = vaults()
  for (const other of [
    [1, 2],
    [1, 2, 4],
    [1, 2, 3, 0],
    [],
  ]) {
    expect(await checkDownload(page, 1, written, new File([
      Uint8Array.from(other),
    ], 'y3p.y3p'))).toBe(false)
  }
  expect(run).not.toHaveBeenCalled()
  expect(await checkDownload(page, 1, written, new File([bytes], 'y3p (1).y3p'))).toBe(true)
  expect(run).toHaveBeenCalledExactlyOnceWith(1, 'finishExport', written)
})

it('can be tried again after it was not recorded', async () => {
  // As the real one: it wipes what it gets.
  const { run, page } = vaults(vi.fn(async (...given: unknown[]) => wipe(given)))
  run.mockImplementationOnce(async (...given) => {
    wipe(given)
    throw new VaultError('NotOpen')
  })
  const file = new File([bytes], 'y3p.y3p')
  await expect(checkDownload(page, 1, written, file)).rejects.toMatchObject({ code: 'RecordBackup' })
  expect(await checkDownload(page, 1, written, file)).toBe(true)
})

it('says that a file cannot be read', async () => {
  const file = new File([bytes], 'y3p.y3p')
  file.arrayBuffer = async () => {
    throw new DOMException('Gone', 'NotReadableError')
  }
  await expect(checkDownload(vaults().page, 1, written, file)).rejects.toMatchObject({ code: 'ReadBack' })
})

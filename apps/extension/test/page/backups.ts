import type { Row } from '@local/app/store/second'
import { addAndRemove } from '@local/app/backup/testing-devices'
import { keyOf, openDatabase, readCopyInfos, write } from '@local/app/store/database'
import { openStore } from '@local/app/store/save'
import { eraseFiles, pack, readFiles } from '@local/app/store/second'
import { loadCore, toUtf8 } from '@y3p/core'

const place = { type: 'default', name: 'y3p' } as const
const clock = { storageMs: null, jumpedMs: 0n }

async function current(): Promise<Row> {
  const { row } = await (await openStore(place)).read(1)
  return row!
}

let old: Row

export const backups = {
  async changedKit(password: string) {
    const core = await loadCore()
    const { vault, kit } = core.createVault({
      password: toUtf8(password),
      setting: 'lowMemory',
      vaultName: 'Home',
      deviceName: 'Laptop',
      kit: 'strict',
      clock,
    })
    vault.newKit({
      credential: {
        type: 'kit',
        code: toUtf8(kit!.code),
        password: toUtf8(password),
      },
    }, 'normal')
    return {
      code: kit!.code,
      file: vault.seal(null).file.toBase64(),
    }
  },

  /** Of each saved state: whether a passkey opens it */
  async passkeys(): Promise<boolean[]> {
    const rows = [
      await current(),
      ...(await readFiles(1)).map(({ row }) => row),
    ]
    return rows.map(row => !!row?.passkey)
  },

  async remember() {
    old = await current()
    return old.deviceId.toHex()
  },

  async fork() {
    const branch = await current()
    await backups.damage('copyNewer')
    await eraseFiles(1)
    old = branch
  },

  async replaceSave(which: 'row' | 'copy') {
    const saved = (await (await openStore(place)).read(1))[which]!
    old = {
      ...saved,
      save: {
        ...saved.save,
        id: crypto.randomUUID(),
      },
    }
    if (which === 'row')
      await backups.damage('copyNewer')
    else
      await backups.rollBackFiles()
  },

  async damageRestore(which: 'history' | 'survivor') {
    const db = await openDatabase(place)
    const [first] = await readCopyInfos(db, 1)
    await write(db, ['copies'], 0, (tx) => {
      tx.objectStore('copies').put(new Uint8Array([1]), keyOf(1, first!))
    })
    db.close()
    if (which === 'survivor') {
      old = await current()
      old.file = new Uint8Array([2])
      await backups.rollBackFiles()
    }
  },

  async originals() {
    return {
      row: (await current())?.save.id ?? null,
      files: await Promise.all((await readFiles(1)).map(async ({ row }) => row && (await pack(row)).toBase64())),
      history: await backups.earlierFiles(),
    }
  },

  async earlierFiles() {
    return (await (await openStore(place)).copies(1)).map(copy => copy.file?.toBase64())
  },

  async rollBackFiles() {
    const folder = await navigator.storage.getDirectory()
    for (const { name } of await readFiles(1)) {
      const writer = await (await folder.getFileHandle(name, { create: true })).createWritable()
      await writer.write(await pack(old))
      await writer.close()
    }
  },

  /** Roll back only the database row, leaving the second copy and drafts where they are. */
  async damage(how: 'missing' | 'copyDifferent' | 'copyNewer' | 'olderThanMark') {
    const newest = await current()
    if (how === 'copyDifferent')
      old.save.count = newest.save.count
    const db = await openDatabase(place)
    const packed = how === 'missing'
      ? null
      : await pack(old)
    await write(db, ['vaults'], 0, (tx) => {
      const rows = tx.objectStore('vaults')
      if (packed)
        rows.put(packed, 1)
      else
        rows.delete(1)
    })
    db.close()
  },

  /** Neither a row nor a second copy is left, only earlier copies and drafts. */
  async onlyEarlier() {
    await backups.damage('missing')
    await eraseFiles(1)
  },

  async afterRecovery() {
    const store = await openStore(place)
    const row = await current()
    const files = await readFiles(1)
    return {
      device: row.deviceId.toHex(),
      drafts: (await store.drafts(1)).map(draft => draft.device.toHex()),
      both: files.every(file => file.row?.save.id === row.save.id),
      mark: row.exported?.mark?.length ?? null,
    }
  },

  /** Another device joined, and was removed. */
  async addAndRemove(password: string, name: string) {
    const core = await loadCore()
    const row = await current()
    const vault = core.unlock({
      saved: row,
      vaultId: row.vaultId,
      deviceId: row.deviceId,
      credential: {
        type: 'password',
        password: toUtf8(password),
        secretKey: row.secretKey,
      },
      clock,
    })
    addAndRemove(core, vault, row, name)
    await (await openStore(place)).save(1, async () => null, async () => ({
      row: {
        ...row,
        ...vault.seal(row),
      },
    }))
  },

  /** A backup with two versions of one password that were changed independently. */
  async branching(password: string) {
    const core = await loadCore()
    const row = await current()
    const vault = core.unlock({
      saved: row,
      vaultId: row.vaultId,
      deviceId: row.deviceId,
      credential: {
        type: 'password',
        password: toUtf8(password),
        secretKey: row.secretKey,
      },
      clock,
    })
    const [trashed, erased, changed] = ['trash', 'erase', 'change'].map(value => vault.addEntry('password', [
      { type: 'name', value },
      {
        type: 'password',
        value: toUtf8('original'),
      },
    ]))
    const first = vault.seal(row)
    vault.confirmSaved(first)
    const fork = (value: string) => {
      const other = core.restoreBackup({
        file: first.file,
        credential: {
          type: 'sessionKey',
          key: vault.sessionKey(),
        },
        deviceName: value,
        clock,
      }).vault
      other.edit(changed!, [
        {
          type: 'password',
          value: toUtf8(value),
        },
      ])
      return other
    }
    const left = fork('left value')
    const right = fork('right value')
    const round = left.prepareRound([
      {
        device: right.device(),
        bytes: right.seal(null).file,
      },
    ], null)
    left.finishRound(round, null)
    const file = left.seal(null).file

    vault.trash(trashed!)
    vault.trash(erased!)
    vault.erase(erased!)
    vault.edit(changed!, [
      {
        type: 'password',
        value: toUtf8('local value'),
      },
    ])
    await (await openStore(place)).save(1, async () => null, async () => ({
      row: {
        ...row,
        ...vault.seal(first),
      },
    }))
    return {
      file: file.toBase64(),
      changed: changed!.toHex(),
    }
  },
}

import type { Core } from './core'
import type { Approval, ClockReport, Credential, Report, Saved, SavedState, Storage, StoredFile } from './types'
import type { Pairing, Vault } from './vault'
import { Buffer } from 'node:buffer'
import { hkdfSync } from 'node:crypto'
import { xchacha20poly1305 } from '@noble/ciphers/chacha.js'
import { toUtf8 } from './text'

// Helpers for the tests: what a client does, without anything that can go wrong.

export const NOW = 1_798_761_600_000
export const DAY = 86_400_000

export const PASSWORD = 'horse-battery'

/** Nothing is known about the clock. */
export const CLOCK: ClockReport = { storageMs: null, jumpedMs: 0n }

export const SERVER: Storage = { type: 'server', address: 'https://sync.example', deviceCode: 'login-for-storage' }

export const hex = (bytes: Uint8Array): string => bytes.toHex()

/** What is behind an error, as far as a client can know. */
export function codeOf(run: () => unknown): unknown {
  try {
    run()
  }
  catch (error) {
    return error instanceof Error && 'code' in error
      ? error.code
      : error
  }
  return undefined
}

/** What the owner of a vault types for a sensitive change. */
export function ownerOf(vault: Vault, password = PASSWORD): Approval {
  return {
    credential: {
      type: 'password',
      password: toUtf8(password),
      secretKey: vault.secretKey(),
    },
  }
}

/** Changes a file as somebody can who has the vault key ("Vault file" in `spec/format.md`). */
export function forge(file: Uint8Array, key: Uint8Array, minReader: number, change = (_plain: Uint8Array) => {}, changeHeader = (_header: Uint8Array) => {}): Uint8Array<ArrayBuffer> {
  const header = file.slice(0, 101 + new DataView(file.buffer, file.byteOffset).getUint32(97))
  const [place, salt, nonce] = [
    header.slice(7, 39),
    header.slice(41, 73),
    header.slice(73, 97),
  ]
  const info = Buffer.concat([
    Buffer.from('y3p/1/file'),
    place,
  ])
  const fileKey = new Uint8Array(hkdfSync('sha256', key, salt, info, 32))
  const plain = xchacha20poly1305(fileKey, nonce, header).decrypt(file.slice(header.length))
  change(plain)
  new DataView(header.buffer).setUint16(39, minReader)
  changeHeader(header)
  const body = xchacha20poly1305(fileKey, nonce, header).encrypt(plain)
  return new Uint8Array([
    ...header,
    ...body,
  ])
}

/** One device of a user, with an open vault and what is saved for it. */
export class Device {
  saved: Saved | null = null

  constructor(readonly core: Core, public vault: Vault) {}

  static create(core: Core, name = 'Laptop'): Device {
    const { vault } = core.createVault({
      password: toUtf8(PASSWORD),
      setting: 'lowMemory',
      vaultName: 'Home',
      deviceName: name,
      kit: null,
      clock: CLOCK,
    })
    return new Device(core, vault).save()
  }

  save(): this {
    const saved = this.vault.seal(this.saved)
    this.#keep(saved)
    return this
  }

  saveState(state: SavedState): void {
    this.#keep({ file: this.saved!.file, state })
  }

  #keep(saved: Saved): void {
    // As from IndexedDB.
    this.saved = structuredClone(saved)
    this.vault.confirmSaved(this.saved)
  }

  /** The key that opens it without hashing. */
  get credential(): Credential {
    return {
      type: 'sessionKey',
      key: this.vault.sessionKey(),
    }
  }

  reopen(): void {
    const { credential, vault } = this
    const [vaultId, deviceId] = [
      vault.id(),
      vault.device(),
    ]
    vault.lock()
    this.vault = this.core.unlock({
      saved: this.saved!,
      vaultId,
      deviceId,
      credential,
      clock: CLOCK,
    })
  }
}

/** The files in storage, by the device id in hex. */
export class Files {
  readonly files = new Map<string, Uint8Array>()

  all(): StoredFile[] {
    return Array.from(this.files, ([device, bytes]) => ({
      device: Uint8Array.fromHex(device),
      bytes,
    }))
  }

  listed(): Uint8Array[] {
    return this.all().map(({ device }) => device)
  }

  of(vault: Vault): Uint8Array | null {
    return this.files.get(hex(vault.device())) ?? null
  }

  upload(device: Device): void {
    const { vault } = device
    const check = vault.checkBeforeUpload(this.of(vault))
    if (check.type !== 'continue')
      throw new Error(check.type)
    const start = vault.uploadStarted(device.saved!, check.ready)
    if (start.type !== 'upload')
      throw new Error(start.type)
    device.saveState(start.state)
    this.files.set(hex(vault.device()), device.saved!.file)
    device.saveState(vault.uploadFinished(device.saved!, start.upload)!)
  }

  /** A round, which must be complete, and an upload if one is needed. */
  sync(device: Device): Report[] {
    const { vault } = device
    const round = vault.prepareRound(this.all(), this.listed())
    const outcome = round.outcome()
    if (outcome.type !== 'complete')
      throw new Error(outcome.type)
    const toSave = vault.finishRound(round, device.saved)
    if (toSave.type === 'state')
      device.saveState(toSave.state)
    if (vault.needsSaving())
      device.save()
    if (vault.needsUpload().type === 'now')
      this.upload(device)
    return round.reports()
  }

  /** A new device, which uploads. */
  join(core: Core, credential: Credential, vaultId: Uint8Array, pairing: Pairing | null = null): Device {
    const { vault } = core.join({
      vaultId,
      deviceId: null,
      files: this.all(),
      listed: this.listed(),
      credential,
      deviceName: 'Phone',
      pairing,
      clock: CLOCK,
    })
    const device = new Device(core, vault).save()
    this.upload(device)
    return device
  }
}

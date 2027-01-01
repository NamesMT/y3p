import type { Assertion, Attestation, Ceremony, Edit, PrfResults, Vault } from '@y3p/core'
import type { Unsealed } from '../keys/lock'
import type { Saving } from '../vault/operations'
import type { SiteCredentialJSON, WaitingCall } from './types'
import { lockEntry } from '../keys/lock'
import { lockOf } from '../vault/locks'
import { VaultError } from '../vault/protocol'
import { prfOf, rpIdOf } from './fitting'

// The passkeys of websites in the vault worker: see `vault/operations.ts`. The private keys never leave the core.

/** What the user chose for a new one, beside what the website says. */
export interface NewPasskeyEntry {
  name: string
  icon: string | null
  hue: number | null
  /** With the extra lock */
  locks: boolean
}

/** The core takes no longer texts. A website can send any. */
const MAX_BYTES = 1024

const B64 = { alphabet: 'base64url', omitPadding: true } as const
const bytesOf = (text: string) => Uint8Array.fromBase64(text, { alphabet: 'base64url' })

export function shortened(text: string): string {
  const { read } = new TextEncoder().encodeInto(text.toWellFormed(), new Uint8Array(MAX_BYTES))
  return text.toWellFormed().slice(0, read)
}

async function ceremonyOf({ call, related, asker: { origin, topOrigin } }: WaitingCall, credentialId?: string): Promise<Ceremony> {
  const rpId = await rpIdOf(call, origin, related)
  if (!rpId)
    throw new VaultError('InvalidValue')
  const prf = prfOf(call, credentialId)
  return {
    rpId,
    challenge: bytesOf(call.challenge),
    origin,
    topOrigin,
    // An open vault and a click are enough, also if the website requires more: see `spec/passkeys.md`, section 1.
    openVaultVerifies: call.verification !== 'discouraged' || !!prf,
    ...(related && { relatedOrigin: true }),
    prf: prf && {
      first: bytesOf(prf.first),
      second: prf.second === null
        ? null
        : bytesOf(prf.second),
    },
  }
}

/** The key that proves that the user gave the password, the kit or the passkey of this device for this request. */
function proofOf(vault: Vault, isVerified: boolean) {
  // A key that is there for something else proves nothing.
  if (!isVerified)
    return null
  const lock = lockOf(vault)
  if (!lock)
    throw new VaultError('Locked')
  return lock
}

function resultsOf(prf: PrfResults | null) {
  if (!prf)
    return null
  try {
    return {
      results: {
        first: prf.first.toBase64(B64),
        ...prf.second && {
          second: prf.second.toBase64(B64),
        },
      },
    }
  }
  finally {
    prf.first.fill(0)
    prf.second?.fill(0)
  }
}

/** Everything that both answers have. */
function credentialOf({ credentialId }: Attestation | Assertion) {
  const id = credentialId.toBase64(B64)
  return {
    id,
    rawId: id,
    type: 'public-key',
    authenticatorAttachment: 'platform',
  }
}

/** A new entry. `Locked` if it needs the key for all entries, and that is not there. */
export async function createSitePasskey(saving: Saving, { name, icon, hue, locks }: NewPasskeyEntry, waiting: WaitingCall, isVerified: boolean): Promise<{ entry: string, json: SiteCredentialJSON, unsealed?: Unsealed }> {
  const { call, asker } = waiting
  if (call.type !== 'create')
    throw new VaultError('InvalidValue')
  const { vault } = saving
  const lock = proofOf(vault, isVerified)
  const ceremony = await ceremonyOf(waiting)
  const account = shortened(call.user.name || call.user.displayName)
  const edits: Edit[] = [
    { type: 'name', value: name },
    ...account
      ? [
          { type: 'account' as const, value: account },
        ]
      : [],
    ...icon === null
      ? []
      : [
          { type: 'icon' as const, value: icon },
        ],
    ...hue === null
      ? []
      : [
          { type: 'iconHue' as const, value: hue },
        ],
    {
      type: 'addWebsite',
      address: new URL(asker.origin).hostname === ceremony.rpId
        ? asker.origin
        : `https://${ceremony.rpId}`,
      subdomains: false,
    },
  ]
  const { entry, attestation } = vault.createSitePasskey(edits, ceremony, {
    userHandle: bytesOf(call.user.id),
    userName: shortened(call.user.name),
    displayName: shortened(call.user.displayName),
  }, lock)
  const id = entry.toHex()
  const unsealed = locks
    ? await lockEntry(saving, id)
    : undefined
  return {
    entry: id,
    unsealed,
    json: {
      ...credentialOf(attestation),
      response: {
        clientDataJSON: attestation.clientData.toBase64(B64),
        attestationObject: attestation.attestationObject.toBase64(B64),
        authenticatorData: attestation.authenticatorData.toBase64(B64),
        publicKey: attestation.publicKey.toBase64(B64),
        publicKeyAlgorithm: -7,
        transports: ['internal'],
      },
      clientExtensionResults: {
        ...call.wantsLargeBlob && {
          largeBlob: { supported: false },
        },
        ...call.wantsCredProps && {
          credProps: { rk: true },
        },
        ...call.prf && {
          prf: {
            enabled: true,
            ...resultsOf(attestation.prf),
          },
        },
      },
    },
  }
}

/** Saves nothing. `Locked` as above, also if the entry has the extra lock. */
export async function signIn(vault: Vault, id: string, waiting: WaitingCall, { isVerified, backedUp }: { isVerified: boolean, backedUp: boolean }): Promise<SiteCredentialJSON> {
  const { call } = waiting
  if (call.type !== 'get')
    throw new VaultError('InvalidValue')
  const entry = vault.list().find(entry => entry.id.toHex() === id)
  const credentialId = entry?.sitePasskey?.credentialId.toBase64(B64)
  // The website named those that it knows.
  if (!credentialId || (call.allow.length && !call.allow.includes(credentialId)))
    throw new VaultError('NotFound')
  // The core refuses a sealed passkey. After a sync, that of a locked entry can still be plain.
  if (entry?.locked && !isVerified)
    throw new VaultError('Locked')
  const ceremony = await ceremonyOf(waiting, credentialId)
  ceremony.backedUp = backedUp
  const assertion = vault.signIn(Uint8Array.fromHex(id), ceremony, proofOf(vault, isVerified))
  return {
    ...credentialOf(assertion),
    response: {
      clientDataJSON: assertion.clientData.toBase64(B64),
      authenticatorData: assertion.authenticatorData.toBase64(B64),
      signature: assertion.signature.toBase64(B64),
      ...assertion.userHandle.length > 0 && {
        userHandle: assertion.userHandle.toBase64(B64),
      },
    },
    clientExtensionResults: {
      ...call.wantsAppid && { appid: false },
      ...ceremony.prf && {
        prf: resultsOf(assertion.prf) ?? {},
      },
    },
  }
}

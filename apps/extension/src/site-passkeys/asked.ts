import type { PrfAsked, SiteCall, SiteCreate, SiteGet } from '@local/app/site-passkeys/types'
import type { Asked } from './page'

// What a page asked for, in the form of `types.ts`. `null` if y3p does not understand all of it: then the browser takes over.

const MINUTE = 60_000
/** How many passkeys a website may name */
const IDS = 200
const TEXT = 1000

/** How long a request waits for the user, in milliseconds. The browser itself ends an autofill request only with the page. */
export function limitOf(call: SiteCall): number {
  return call.type === 'get' && call.isConditional
    ? 365 * 24 * 60 * MINUTE
    : Math.min(Math.max(call.timeout ?? 5 * MINUTE, 2 * MINUTE), 10 * MINUTE)
}

class Refused extends Error {}
function refuse(): never {
  throw new Refused()
}

type Values = Record<string, unknown>
function valuesOf(value: unknown): Values {
  return typeof value === 'object' && value !== null
    ? value as Values
    : refuse()
}
function listOf(value: unknown): unknown[] {
  return Array.isArray(value) && value.length <= IDS
    ? Array.from(value)
    : refuse()
}
function isBoolean(value: unknown): boolean {
  return typeof value === 'boolean'
    ? value
    : refuse()
}
function textOf(value: unknown, limit = TEXT): string {
  return typeof value === 'string' && value.length <= limit
    ? value
    : refuse()
}

/** Bytes in base64url. `least` and `most` count them. */
function bytesOf(value: unknown, least: number, most: number): string {
  const text = textOf(value, Math.ceil(most * 4 / 3))
  return /^[\w-]*$/.test(text) && text.length % 4 !== 1 && text.length >= Math.ceil(least * 4 / 3)
    ? text
    : refuse()
}
const idOf = (value: unknown) => bytesOf(value, 1, 1023)

function prfOf(value: unknown): PrfAsked {
  const { first, second } = valuesOf(value)
  return {
    first: bytesOf(first, 0, 1024),
    second: second === undefined || second === null
      ? null
      : bytesOf(second, 0, 1024),
  }
}

function verificationOf(value: unknown): SiteGet['verification'] {
  return value === 'required' || value === 'preferred' || value === 'discouraged'
    ? value
    : refuse()
}

/** Checks the whole form, and leaves out everything else. The process of a page can be taken over. */
export function checkedCall(value: unknown): SiteCall | null {
  try {
    const call = valuesOf(value)
    const { timeout } = call
    const both = {
      rpId: call.rpId === null
        ? null
        : textOf(call.rpId, 253),
      challenge: bytesOf(call.challenge, 1, 1024),
      verification: verificationOf(call.verification),
      timeout: timeout === null || (typeof timeout === 'number' && timeout >= 0 && Number.isFinite(timeout))
        ? timeout
        : refuse(),
    }
    if (call.type === 'get') {
      const prfFor = Object.entries(valuesOf(call.prfFor))
      return {
        type: 'get',
        isConditional: isBoolean(call.isConditional),
        ...both,
        allow: listOf(call.allow).map(idOf),
        prf: call.prf === null
          ? null
          : prfOf(call.prf),
        prfFor: prfFor.length <= IDS
          ? Object.fromEntries(prfFor.map(([id, asked]) => [
              idOf(id),
              prfOf(asked),
            ]))
          : refuse(),
        wantsAppid: isBoolean(call.wantsAppid),
      } satisfies SiteGet
    }
    if (call.type !== 'create')
      return null
    const user = valuesOf(call.user)
    const prf = call.prf === null
      ? null
      : valuesOf(call.prf)
    return {
      type: 'create',
      ...both,
      rpName: textOf(call.rpName),
      user: {
        id: bytesOf(user.id, 1, 64),
        name: textOf(user.name),
        displayName: textOf(user.displayName),
      },
      exclude: listOf(call.exclude).map(idOf),
      prf: prf && {
        eval: prf.eval === null
          ? null
          : prfOf(prf.eval),
      },
      wantsCredProps: isBoolean(call.wantsCredProps),
      ...call.wantsLargeBlob !== undefined && {
        wantsLargeBlob: isBoolean(call.wantsLargeBlob),
      },
    } satisfies SiteCreate
  }
  catch (error) {
    if (error instanceof Refused)
      return null
    throw error
  }
}

const isMissing = (value: unknown): value is undefined | null => value === undefined || value === null

/** The ids of a list. Something else than a passkey in it is not for y3p. */
function idsOf(value: unknown): unknown[] {
  return value === undefined
    ? []
    : listOf(value).map((item) => {
        const { type, id } = valuesOf(item)
        return type === 'public-key'
          ? id
          : refuse()
      })
}

/**
 * Only what a passkey of y3p can do: section "What goes to the browser at once" of the plan. `isForKey`: the website would rather have a
 * security key or a phone, so it is for y3p only if it names a passkey that is here.
 */
export function callOf({ type, mediation, publicKey }: Asked): { call: SiteCall, isForKey: boolean } | null {
  try {
    const options = valuesOf(publicKey)
    const extensions = isMissing(options.extensions)
      ? {}
      : valuesOf(options.extensions)
    const isConditional = mediation === 'conditional'
    if (!isConditional && !isMissing(mediation) && mediation !== 'optional' && mediation !== 'required')
      return null
    if (!isMissing(extensions.payment) || !isMissing(extensions.remoteDesktopClientOverride)
      || extensions.enforceCredentialProtectionPolicy) {
      return null
    }
    const [hint] = options.hints === undefined
      ? []
      : listOf(options.hints)
    const isForKey = hint === 'security-key' || hint === 'hybrid'
    const prf = isMissing(extensions.prf)
      ? null
      : valuesOf(extensions.prf)
    const both = {
      type,
      challenge: options.challenge,
      timeout: options.timeout ?? null,
    }

    let call
    if (type === 'get') {
      if (!isMissing(extensions.largeBlob)) {
        const { read, write } = valuesOf(extensions.largeBlob)
        if (read || !isMissing(write))
          return null
      }
      const allow = idsOf(options.allowCredentials)
      const byId = isMissing(prf?.evalByCredential)
        ? {}
        : valuesOf(prf.evalByCredential)
      // Of an id that is not in the list, the browser says what is wrong.
      if ((isForKey && !allow.length) || Object.keys(byId).some(id => !allow.includes(id)))
        return null
      call = {
        ...both,
        isConditional,
        rpId: options.rpId ?? null,
        allow,
        verification: options.userVerification ?? 'preferred',
        prf: prf?.eval ?? null,
        prfFor: byId,
        wantsAppid: !isMissing(extensions.appid),
      }
    }
    else {
      const rp = valuesOf(options.rp)
      const selection = isMissing(options.authenticatorSelection)
        ? {}
        : valuesOf(options.authenticatorSelection)
      const algorithms = listOf(options.pubKeyCredParams).map(valuesOf)
      const { support } = isMissing(extensions.largeBlob)
        ? {}
        : valuesOf(extensions.largeBlob)
      if (isConditional || isForKey
        // An empty list means the usual ones, and ES256 is one of them.
        || (algorithms.length && !algorithms.some(({ type, alg }) => type === 'public-key' && alg === -7))
        || (selection.authenticatorAttachment !== undefined && selection.authenticatorAttachment !== 'platform')
        || options.attestation === 'enterprise'
        || (support !== undefined && support !== 'preferred')
        || !isMissing(prf?.evalByCredential)) {
        return null
      }
      call = {
        ...both,
        rpId: rp.id ?? null,
        rpName: rp.name,
        user: options.user,
        exclude: idsOf(options.excludeCredentials),
        verification: selection.userVerification ?? 'preferred',
        prf: prf && { eval: prf.eval ?? null },
        wantsCredProps: !!extensions.credProps,
        ...!isMissing(extensions.largeBlob) && { wantsLargeBlob: true },
      }
    }
    const checked = checkedCall(call)
    return checked && { call: checked, isForKey }
  }
  catch (error) {
    if (error instanceof Refused)
      return null
    throw error
  }
}

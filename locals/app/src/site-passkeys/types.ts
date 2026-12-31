// What a website asks of the passkeys in the vault, on its way from the page to the vault and back. A passkey of a
// website is a *site passkey* in code: "passkey" alone is the one that unlocks a vault (`passkey.ts`).

/** Base64url without `=`. */
type B64 = string

export interface PrfAsked { first: B64, second: B64 | null }

export interface SiteGet {
  type: 'get'
  isConditional: boolean
  rpId: string | null
  challenge: B64
  allow: B64[]
  verification: 'required' | 'preferred' | 'discouraged'
  timeout: number | null
  prf: PrfAsked | null
  prfFor: Record<B64, PrfAsked>
  /** It also takes old security keys. The answer says that this is none. */
  wantsAppid: boolean
}
export interface SiteCreate {
  type: 'create'
  rpId: string | null
  rpName: string
  challenge: B64
  user: { id: B64, name: string, displayName: string }
  exclude: B64[]
  verification: SiteGet['verification']
  timeout: number | null
  /** `null`: not asked for */
  prf: { eval: PrfAsked | null } | null
  wantsCredProps: boolean
  /** Optional storage of an opaque value. y3p reports that it cannot store one. */
  wantsLargeBlob?: boolean
}
export type SiteCall = SiteGet | SiteCreate

/** Everything here is from the browser. */
export interface Asker { tabId: number, frameId: number, documentId: string, windowId: number, origin: string, topOrigin: string | null }
export interface WaitingCall { id: string, call: SiteCall, asker: Asker, until: number, related?: { rpId: string, origin: string } }

export type SiteAnswer
  = | { type: 'browser' }
    | { type: 'refused', name: 'NotAllowedError' | 'InvalidStateError' }
    | { type: 'credential', json: SiteCredentialJSON }

/** From the bridge to the background worker */
export type FromBridge = { sitePasskeys: 'ask', id: string, call: SiteCall, hasGesture: boolean, isAllowed: boolean, isCrossOrigin: boolean }
  | { sitePasskeys: 'abort', id: string } | { sitePasskeys: 'taken' }
/** Its reply. After `wait`, a `ToBridge` follows. */
export type AskReply = 'browser' | { until: number }
export interface ToBridge { sitePasskeys: 'answer', id: string, answer: SiteAnswer }

export type SiteCredentialJSON = RegistrationResponseJSON | AuthenticationResponseJSON

// The options that each page of the lab sends, as JSON with base64url for bytes. `button` is the ordinary one, the
// others change one thing, and those whose names begin with `shape-` copy what a large website sends. Where nobody
// says publicly what that website sends, the comment says so.

export interface Descriptor {
  type: 'public-key'
  id: string
  transports?: string[]
}

export interface ShapeInput {
  challenge: string
  rpId: string
  origin: string
  user: { id: string, name: string, displayName: string }
  /** The passkeys of this user, in the order in which they were made. */
  mine: Descriptor[]
  /** What the page asked for: `?variant=` in its address. */
  variant: string | null
}

export interface Shape {
  /** UV must be 1, for creating and signing in. */
  requireUV: boolean
  /** Algorithms that the lab accepts: those that the options offer. */
  algorithms: number[]
  create: (input: ShapeInput) => Record<string, unknown>
  get: (input: ShapeInput) => Record<string, unknown>
}

const ES256 = { type: 'public-key', alg: -7 }
const RS256 = { type: 'public-key', alg: -257 }
const EDDSA = { type: 'public-key', alg: -8 }
/** What prf gets: the same every time, so a test can compare the results of two sign-ins. */
export const PRF_FIRST = new TextEncoder().encode('passkey-lab prf first').toBase64({ alphabet: 'base64url', omitPadding: true })
export const PRF_SECOND = new TextEncoder().encode('passkey-lab prf second').toBase64({ alphabet: 'base64url', omitPadding: true })

const rp = (input: ShapeInput, name = 'Passkey Lab') => ({ id: input.rpId, name })

const button: Shape = {
  requireUV: false,
  algorithms: [-7, -257],
  create: input => ({
    challenge: input.challenge,
    rp: rp(input),
    user: input.user,
    pubKeyCredParams: [ES256, RS256],
    authenticatorSelection: { residentKey: 'required', requireResidentKey: true, userVerification: 'preferred' },
    attestation: 'none',
    timeout: 300_000,
    extensions: { credProps: true },
  }),
  get: input => ({
    challenge: input.challenge,
    rpId: input.rpId,
    allowCredentials: [],
    userVerification: 'preferred',
    timeout: 300_000,
  }),
}

/** With the same options as `button`, but some lines changed. */
function like(changes: Partial<Shape> & { more?: { create?: object, get?: object } }): Shape {
  const { more, ...rest } = changes
  return {
    ...button,
    create: input => ({
      ...button.create(input),
      ...more?.create,
    }),
    get: input => ({
      ...button.get(input),
      ...more?.get,
    }),
    ...rest,
  }
}

export const shapes: Record<string, Shape> = {
  'button': button,
  // The page asks while it loads, with `mediation: 'conditional'`.
  'autofill': button,
  // The page stops its own request.
  'abort': button,
  // The least that a website may send: no RP ID, so it is the host, and nothing about the authenticator.
  'bare': {
    requireUV: false,
    algorithms: [-7],
    create: input => ({
      challenge: input.challenge,
      rp: { name: 'Passkey Lab' },
      user: input.user,
      pubKeyCredParams: [ES256],
    }),
    get: input => ({ challenge: input.challenge, allowCredentials: input.mine }),
  },
  'exclude': like({
    create: input => ({
      ...button.create(input),
      excludeCredentials: input.mine,
    }),
    get: input => ({
      ...button.get(input),
      allowCredentials: input.mine,
    }),
  }),
  // `?variant=enable` only turns it on and asks for a value per passkey when signing in.
  'prf': like({
    create: input => ({
      ...button.create(input),
      extensions: {
        credProps: true,
        prf: input.variant === 'enable'
          ? {}
          : {
              eval: { first: PRF_FIRST },
            },
      },
    }),
    get: input => ({
      ...button.get(input),
      allowCredentials: input.variant === 'enable'
        ? input.mine
        : [],
      extensions: {
        prf: input.variant === 'enable'
          ? {
              evalByCredential: Object.fromEntries(input.mine.map(({ id }) => [
                id,
                { first: PRF_FIRST },
              ])),
            }
          : {
              eval: { first: PRF_FIRST, second: PRF_SECOND },
            },
      },
    }),
  }),
  // Refuses UV 0.
  'strict': like({
    requireUV: true,
    more: {
      create: {
        authenticatorSelection: { residentKey: 'required', requireResidentKey: true, userVerification: 'required' },
      },
      get: { userVerification: 'required' },
    },
  }),
  // The website also accepts old U2F credentials. An answer with a passkey reports appid: false.
  'appid': like({
    get: input => ({
      ...button.get(input),
      allowCredentials: input.mine,
      extensions: { appid: `${input.origin}/app-id` },
    }),
  }),

  // duo-labs/webauthn.io, homepage/services/registration.py and authentication.py, with the defaults of its form:
  // resident key preferred, UV discouraged, no attestation, all algorithms in the order of the form, credProps added
  // by the view, no timeout. The user id is the bytes of "webauthnio-" and the name.
  'shape-webauthn-io': {
    requireUV: false,
    algorithms: [-8, -7, -257],
    create: input => ({
      challenge: input.challenge,
      rp: rp(input, input.rpId),
      user: input.user,
      pubKeyCredParams: [EDDSA, ES256, RS256],
      authenticatorSelection: { residentKey: 'preferred', requireResidentKey: false, userVerification: 'discouraged' },
      attestation: 'none',
      excludeCredentials: input.mine,
      extensions: { credProps: true },
    }),
    get: input => ({
      challenge: input.challenge,
      rpId: input.rpId,
      allowCredentials: input.mine.slice(-64),
      userVerification: 'discouraged',
    }),
  },
  // Google's guide for websites (developers.google.com/identity/passkeys/developer-guides/server-registration and
  // server-authentication): a platform authenticator, resident key required, UV preferred, no attestation, the
  // descriptors with their transports, 5 minutes, and no list when signing in. The algorithms are not in the guide:
  // these are those of the library that it uses.
  'shape-google': {
    requireUV: false,
    algorithms: [-8, -7, -257],
    create: input => ({
      challenge: input.challenge,
      rp: rp(input, 'Google'),
      user: input.user,
      pubKeyCredParams: [EDDSA, ES256, RS256],
      authenticatorSelection: {
        authenticatorAttachment: 'platform',
        residentKey: 'required',
        requireResidentKey: true,
        userVerification: 'preferred',
      },
      attestation: 'none',
      excludeCredentials: input.mine,
      timeout: 300_000,
    }),
    get: input => ({
      challenge: input.challenge,
      rpId: input.rpId,
      allowCredentials: [],
      userVerification: 'preferred',
      timeout: 300_000,
    }),
  },
  // GitHub says publicly only that its passkeys need UV and are discoverable, and that the sign-in page asks as
  // "autofill". The rest is what most websites send. Signing in also works with an empty list from a button.
  'shape-github': {
    requireUV: true,
    algorithms: [-7, -257],
    create: input => ({
      challenge: input.challenge,
      rp: rp(input, 'GitHub'),
      user: input.user,
      pubKeyCredParams: [ES256, RS256],
      authenticatorSelection: { residentKey: 'required', requireResidentKey: true, userVerification: 'required' },
      attestation: 'none',
      excludeCredentials: input.mine,
      timeout: 300_000,
      extensions: { credProps: true },
    }),
    get: input => ({
      challenge: input.challenge,
      rpId: input.rpId,
      allowCredentials: [],
      userVerification: 'required',
      timeout: 300_000,
    }),
  },
  // Microsoft says publicly that its accounts need UV and that a tenant can demand an attestation, which synced
  // passkeys can't give. Its options are not public: these ask for an attestation, which a website must accept as
  // `none`, and add the extensions of Windows Hello, which a client that doesn't know them leaves out.
  'shape-microsoft': {
    requireUV: true,
    algorithms: [-7, -257],
    create: input => ({
      challenge: input.challenge,
      rp: rp(input, 'Microsoft'),
      user: input.user,
      pubKeyCredParams: [ES256, RS256],
      authenticatorSelection: { residentKey: 'required', requireResidentKey: true, userVerification: 'required' },
      attestation: 'direct',
      excludeCredentials: input.mine,
      timeout: 600_000,
      extensions: {
        hmacCreateSecret: true,
        credentialProtectionPolicy: 'userVerificationOptional',
        enforceCredentialProtectionPolicy: false,
        credProps: true,
      },
    }),
    get: input => ({
      challenge: input.challenge,
      rpId: input.rpId,
      allowCredentials: input.mine,
      userVerification: 'required',
      timeout: 600_000,
    }),
  },
  // Amazon publishes nothing about its options. This is the shape that sends hints and asks only for the platform
  // authenticator, with a list of the user's passkeys when signing in.
  'shape-amazon': {
    requireUV: false,
    algorithms: [-7, -257],
    create: input => ({
      challenge: input.challenge,
      rp: rp(input, 'Amazon'),
      user: input.user,
      pubKeyCredParams: [ES256, RS256],
      authenticatorSelection: {
        authenticatorAttachment: 'platform',
        residentKey: 'required',
        requireResidentKey: true,
        userVerification: 'preferred',
      },
      hints: ['client-device'],
      attestation: 'none',
      excludeCredentials: input.mine,
      timeout: 120_000,
    }),
    get: input => ({
      challenge: input.challenge,
      rpId: input.rpId,
      allowCredentials: input.mine,
      hints: ['client-device'],
      userVerification: 'preferred',
      timeout: 120_000,
    }),
  },
}

// The pages of the lab. Each page of the website has a field for the name, buttons, and `window.lab`, through which a
// test does what the buttons do, with changes, and reads what happened.

/** Runs in every page of the website. */
const SCRIPT = String.raw`
const query = new URLSearchParams(location.search)
const page = location.pathname.slice(1) || 'button'
const output = document.querySelector('output')
const b64 = value => (value instanceof ArrayBuffer ? new Uint8Array(value) : new Uint8Array(value.buffer, value.byteOffset, value.byteLength))
  .toBase64({ alphabet: 'base64url', omitPadding: true })
const bytes = text => Uint8Array.fromBase64(text, { alphabet: 'base64url' })
/** For JSON: bytes as base64url. */
const plain = value => value instanceof ArrayBuffer || ArrayBuffer.isView(value)
  ? b64(value)
  : Array.isArray(value)
    ? value.map(plain)
    : value && typeof value === 'object'
      ? Object.fromEntries(Object.entries(value).map(([name, item]) => [name, plain(item)]))
      : value
const values = ({ first, second }) => ({ first: bytes(first), ...second === undefined ? {} : { second: bytes(second) } })

/** The options of the server, with bytes where the standard has them. */
function decode(options) {
  options = structuredClone(options)
  options.challenge = bytes(options.challenge)
  if (options.user)
    options.user.id = bytes(options.user.id)
  for (const list of [options.excludeCredentials, options.allowCredentials])
    list?.forEach(item => item.id = bytes(item.id))
  const prf = options.extensions?.prf
  if (prf?.eval)
    prf.eval = values(prf.eval)
  if (prf?.evalByCredential)
    prf.evalByCredential = Object.fromEntries(Object.entries(prf.evalByCredential).map(([id, item]) => [id, values(item)]))
  return options
}

/** The answer as the standard writes it in JSON, without toJSON, which the page also records. */
function encode(credential) {
  const answer = credential.response
  const response = { clientDataJSON: b64(answer.clientDataJSON) }
  if (answer.attestationObject) {
    response.attestationObject = b64(answer.attestationObject)
    response.transports = answer.getTransports?.() ?? []
    const key = answer.getPublicKey?.()
    if (key)
      response.publicKey = b64(key)
    response.publicKeyAlgorithm = answer.getPublicKeyAlgorithm?.()
    if (answer.getAuthenticatorData)
      response.authenticatorData = b64(answer.getAuthenticatorData())
  }
  else {
    response.authenticatorData = b64(answer.authenticatorData)
    response.signature = b64(answer.signature)
    if (answer.userHandle)
      response.userHandle = b64(answer.userHandle)
  }
  return {
    id: credential.id,
    rawId: b64(credential.rawId),
    type: credential.type,
    authenticatorAttachment: credential.authenticatorAttachment ?? undefined,
    response,
    clientExtensionResults: plain(credential.getClientExtensionResults()),
  }
}

async function post(path, body) {
  const response = await fetch(path, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) })
  return response.json()
}

function show(result) {
  lab.results.push(result)
  output.dataset.state = result.error ? 'error' : result.verdict?.verified === false ? 'refused' : 'done'
  output.textContent = result.error
    ? 'Error: ' + result.error
    : result.verdict
      ? (result.verdict.verified ? 'Verified: ' : 'Refused: ') + (result.verdict.verified ? result.verdict.userName : result.verdict.error)
      : 'Held'
  return result
}

/**
 * One request. 'more' goes beside 'publicKey', such as 'mediation' or 'signal'. 'change' changes the options, as a
 * client might that does not follow them. With '?hold' in the address, or 'hold: true', the answer is only kept.
 */
async function ceremony(type, { more = {}, change = {}, hold = query.has('hold'), name } = {}) {
  const kind = type === 'create' ? 'registration' : 'authentication'
  let options
  const field = document.querySelector('#name')
  if (name !== undefined)
    field.value = name
  try {
    options = await post('/api/options', { page, kind, name: field.value, variant: query.get('variant') })
    const credential = await navigator.credentials[type]({ ...more, publicKey: { ...decode(options), ...change } })
    if (!credential)
      return show({ kind, error: 'null' })
    const json = encode(credential)
    let toJSON = null
    try {
      toJSON = credential.toJSON?.() ?? null
    }
    catch (error) {
      toJSON = { error: String(error) }
    }
    if (hold)
      return show({ kind, json, toJSON, held: true })
    return show({ kind, json, toJSON, verdict: await post('/api/answer', { json, toJSON }) })
  }
  catch (error) {
    return show({ kind, error: error?.name ?? String(error), isReason: error === lab.reason, message: String(error?.message ?? '') })
  }
}

globalThis.lab = {
  page,
  results: [],
  reason: new Error('The website stopped'),
  controller: null,
  register: options => ceremony('create', options),
  signIn: options => ceremony('get', options),
  /** Starts a request that the page stops with 'stop'. */
  stoppable(type) {
    lab.controller = new AbortController()
    return ceremony(type, { more: { signal: lab.controller.signal } })
  },
  stop: () => lab.controller?.abort(lab.reason),
  send: (json, toJSON = null) => post('/api/answer', { json, toJSON }),
}
document.querySelector('#register')?.addEventListener('click', () => page === 'abort' ? lab.stoppable('create') : lab.register())
document.querySelector('#sign-in')?.addEventListener('click', () => page === 'abort' ? lab.stoppable('get') : lab.signIn())
document.querySelector('#stop')?.addEventListener('click', () => lab.stop())
if (page === 'abort' && query.has('after')) {
  lab.started = lab.stoppable(query.get('type') ?? 'get')
  setTimeout(lab.stop, Number(query.get('after')))
}
if (page === 'autofill')
  lab.started = PublicKeyCredential.isConditionalMediationAvailable?.().then(isAvailable => isAvailable
    ? lab.signIn({ more: { mediation: 'conditional' } })
    : show({ kind: 'authentication', error: 'NoConditionalMediation' }))
`

const escape = (text: string) => text.replace(/[&<>"]/g, sign => `&#${sign.charCodeAt(0)};`)

function html(title: string, body: string): string {
  return `<!doctype html><html lang="en"><meta charset="utf-8"><title>${escape(title)}</title><body>${body}</body></html>`
}

/** A page of the website that asks for passkeys. */
export function websitePage(page: string, list: string[]): string {
  const autofill = page === 'autofill'
    ? ' webauthn'
    : ''
  const abort = page === 'abort'
    ? '<button id="stop" type="button">Stop</button>'
    : ''
  return html(`Passkey Lab: ${page}`, `
    <h1>Passkey Lab: ${escape(page)}</h1>
    <form onsubmit="return false">
      <label>Name <input id="name" name="username" value="alex" autocomplete="username${autofill}"></label>
      <button id="register" type="button">Create passkey</button>
      <button id="sign-in" type="button">Sign in</button>
      ${abort}
    </form>
    <output aria-live="polite"></output>
    <nav>${list.map(name => `<a href="/${name}">${escape(name)}</a>`).join(' ')}</nav>
    <script type="module">${SCRIPT}</script>`)
}

/** A page with a frame. `allow` is its attribute, or `null`. */
export function framePage(title: string, src: string, { allow, sandbox }: { allow: string | null, sandbox?: string }): string {
  const attributes = [
    `src="${escape(src)}"`,
    allow === null
      ? ''
      : `allow="${escape(allow)}"`,
    sandbox === undefined
      ? ''
      : `sandbox="${escape(sandbox)}"`,
  ].filter(Boolean).join(' ')
  return html(title, `<h1>${escape(title)}</h1><iframe ${attributes} width="800" height="400"></iframe>`)
}

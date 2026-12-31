import type { CloudType } from '@local/ui'
import type { Account, GivenLogin } from './login'
import type { StorageProblem } from './storage'
import { platform } from '../platform'
import { driveAccount, SCOPE } from './drive'
import { checkFirst, checkReach, jsonOf, send } from './http'
import { LOGINS } from './names'
import { ONEDRIVE_SCOPE } from './onedrive'
import { StorageError } from './storage'

// Signing in to Google or Microsoft, in a page: a worker cannot. The address of their page and what
// comes back are only here. y3p keeps no refresh token, and there is no secret: a login ends after about an hour, and
// only the extension can ask for another one without opening a window.

/** Those that this build can use. */
export function clouds(): CloudType[] {
  const { clients } = platform.signIn
  return (Object.keys(clients) as CloudType[]).filter(type => clients[type])
}

const GOOGLE_PAGE = 'https://accounts.google.com/o/oauth2/v2/auth'
/** `common`: personal accounts, and those of work and school. */
const MICROSOFT = 'https://login.microsoftonline.com/common/oauth2/v2.0'
const LOCK = 'cloud-login'
/** So much of its time a login must have left. */
const LEFT = 5 * 60_000

export type SignInProblem = 'closed' | 'notAllowed' | StorageProblem

interface Login {
  token: string
  until: number
}
interface SignedIn { login: Login, account: Account }

/** Then what the browser answers says nothing about the user. */
let isClosing = false
addEventListener('pagehide', () => isClosing = true)
// The browser kept the page for its back button.
addEventListener('pageshow', () => isClosing = false)

checkFirst(async () => await platform.permissions.maySend?.() ?? true)

const keyOf = ({ type, id }: Account): string => `${type} ${id}`

async function readLogins(): Promise<Record<string, Login>> {
  const { [LOGINS]: logins } = await platform.session.get<Record<string, Record<string, Login>>>(LOGINS)
  return logins ?? {}
}

/** Under the lock. `null`: forgets it. */
async function keep(account: Account, login: Login | null): Promise<void> {
  const { [keyOf(account)]: _, ...logins } = await readLogins()
  await platform.session.set({
    [LOGINS]: login
      ? { ...logins, [keyOf(account)]: login }
      : logins,
  })
}

function loginIn(token: string, seconds: unknown, asked: number): Login {
  return {
    token,
    until: asked + (Number(seconds) || 0) * 1000,
  }
}
function hasScope(scopes: string | null | undefined, scope: string): boolean {
  return !!scopes?.split(' ').some(given => given.toLowerCase() === scope.toLowerCase())
}

/** What came back in the address, or `null`: the user closed the window, or without one, somebody has to be asked. */
async function visit(type: CloudType, page: string, query: Record<string, string>, interactive: boolean, name: string | null): Promise<URLSearchParams | null> {
  await checkReach()
  const state = crypto.getRandomValues(new Uint8Array(16)).toHex()
  const address = `${page}?${new URLSearchParams({
    ...query,
    redirect_uri: platform.signIn.returnAddress(type),
    state,
    ...(name && { login_hint: name }),
    ...(!interactive
      ? { prompt: 'none' }
      : !name && { prompt: 'select_account' }),
  })}`
  const back = await platform.signIn.visit(address, interactive).catch(() => undefined)
  if (typeof back !== 'string') {
    if (isClosing)
      throw new StorageError('busy')
    if (back === undefined || (!platform.signIn.prepare && !navigator.onLine))
      throw new StorageError('offline')
    return null
  }
  const given = new URLSearchParams(URL.parse(back)?.hash.slice(1))
  return given.get('state') === state
    ? given
    : null
}

type Ask = (client: string, interactive: boolean, name: string | null) => Promise<SignedIn | 'notAllowed' | null>

const askGoogle: Ask = async (client, interactive, name) => {
  const asked = Date.now()
  const given = await visit('googleDrive', GOOGLE_PAGE, { client_id: client, response_type: 'token', scope: SCOPE }, interactive, name)
  const token = given?.get('access_token')
  if (!token)
    return null
  // The user can sign in and leave the box for the files empty.
  if (!hasScope(given!.get('scope'), SCOPE))
    return 'notAllowed'
  return {
    login: loginIn(token, given!.get('expires_in'), asked),
    account: {
      type: 'googleDrive',
      ...await driveAccount(async () => token),
    },
  }
}

const askMicrosoft: Ask = async (client, interactive, name) => {
  const asked = Date.now()
  const verifier = crypto.getRandomValues(new Uint8Array(32)).toBase64({ alphabet: 'base64url', omitPadding: true })
  const challenge = new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(verifier)))
  const scope = `openid profile ${ONEDRIVE_SCOPE}`
  const given = await visit('oneDrive', `${MICROSOFT}/authorize`, {
    client_id: client,
    response_type: 'code',
    response_mode: 'fragment',
    scope,
    code_challenge: challenge.toBase64({ alphabet: 'base64url', omitPadding: true }),
    code_challenge_method: 'S256',
  }, interactive, name)
  const code = given?.get('code')
  if (!code)
    return null
  const answer = await send({
    method: 'POST',
    url: `${MICROSOFT}/token`,
    headers: { 'content-type': 'application/x-www-form-urlencoded' },
    body: `${new URLSearchParams({
      client_id: client,
      grant_type: 'authorization_code',
      code,
      redirect_uri: platform.signIn.returnAddress('oneDrive'),
      code_verifier: verifier,
      scope,
    })}`,
    most: 64 * 1024,
  })
  // It can be used once, for a few minutes: signing in again helps.
  const { status } = answer
  if (status === 400)
    return null
  if (status !== 200) {
    throw new StorageError(status === 429 || status >= 500
      ? 'busy'
      : 'notStorage')
  }
  const { access_token: token, id_token: id, expires_in: seconds, scope: scopes } = jsonOf(answer) ?? {}
  const account = typeof id === 'string'
    ? accountOf(id)
    : null
  if (typeof token !== 'string' || !token || !account)
    throw new StorageError('notStorage')
  if (typeof scopes !== 'string' || !hasScope(scopes.replaceAll('https://graph.microsoft.com/', ''), ONEDRIVE_SCOPE))
    return 'notAllowed'
  return {
    login: loginIn(token, seconds, asked),
    account,
  }
}

const ID = /^[\w-]{1,64}$/

/** Who it is. Its signature is not checked: it came from Microsoft itself, and only names the account. */
function accountOf(token: string): Account | null {
  let claims
  try {
    claims = jsonOf({
      bytes: Uint8Array.fromBase64(token.split('.')[1] ?? '', { alphabet: 'base64url' }),
    })
  }
  catch {}
  const { tid, oid, preferred_username: name } = claims ?? {}
  return typeof tid === 'string' && typeof oid === 'string' && ID.test(tid) && ID.test(oid)
    ? {
        type: 'oneDrive',
        id: `${tid}.${oid}`,
        name: typeof name === 'string'
          ? name.slice(0, 200)
          : '',
      }
    : null
}

async function ask(type: CloudType, interactive: boolean, name: string | null): ReturnType<Ask> {
  const client = platform.signIn.clients[type]
  if (!client)
    return null
  return await (type === 'googleDrive'
    ? askGoogle
    : askMicrosoft)(client, interactive, name)
}

/**
 * With the window of the service, so only after a click. `needed`: the account of a vault. Then whoever signs in to
 * another one is told so, and nothing is kept.
 */
export async function signIn(type: CloudType, needed: Account | null): Promise<Account | { why: SignInProblem }> {
  let given
  try {
    given = await ask(type, true, needed?.name || null)
  }
  catch (error) {
    if (error instanceof StorageError)
      return { why: error.code }
    throw error
  }
  if (!given)
    return { why: 'closed' }
  if (given === 'notAllowed')
    return { why: given }
  const { login, account } = given
  if (needed && account.id !== needed.id)
    return { why: 'account' }
  await navigator.locks.request(LOCK, () => keep(account, login))
  return account
}

/** For the vault worker, and never with a window. `ended`: what the service does not take any more. */
export async function loginFor(account: Account, ended: string | null): Promise<GivenLogin> {
  // Several vaults and pages can ask at once.
  return await navigator.locks.request(LOCK, async () => {
    const known = (await readLogins())[keyOf(account)]
    if (known && known.token !== ended && known.until - LEFT > Date.now())
      return { token: known.token }
    // Or the button “Sign in” would find it again, and open no window.
    if (known)
      await keep(account, null)
    let given
    try {
      given = await ask(account.type, false, account.name || null)
    }
    catch (error) {
      if (error instanceof StorageError)
        return { why: error.code }
      throw error
    }
    // The browser can be signed in to several accounts.
    if (!given || given === 'notAllowed' || given.account.id !== account.id)
      return { why: 'signIn' }
    await keep(account, given.login)
    return { token: given.login.token }
  })
}

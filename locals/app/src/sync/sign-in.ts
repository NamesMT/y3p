import type { CloudType } from '@local/ui'
import type { SignInWay } from '../platform'
import type { Answer } from './http'
import type { Account, GivenLogin } from './login'
import type { Login } from './saved-logins'
import type { StorageProblem } from './storage'
import { platform } from '../platform'
import { driveAccount, SCOPE } from './drive'
import { checkFirst, checkReach, jsonOf, send } from './http'
import { LOGINS } from './names'
import { ONEDRIVE_SCOPE } from './onedrive'
import { accountKey, isNeeded, noteAsks, savedLogin, saveLogin, wantsToAsk } from './saved-logins'
import { StorageError } from './storage'

// Signing in to Google or Microsoft, in a page: a worker cannot. The address of their page and what
// comes back are only here. There is no secret: a login ends after about an hour. The extension asks for another one
// without opening a window. A website cannot, but Microsoft lets it renew one for a day. Google would want a server.

/** Those that this build can use. */
export function clouds(): CloudType[] {
  const { clients } = platform.signIn
  return (Object.keys(clients) as CloudType[]).filter(type => clients[type])
}

const GOOGLE_PAGE = 'https://accounts.google.com/o/oauth2/v2/auth'
/** `common`: personal accounts, and those of work and school. */
const MICROSOFT = 'https://login.microsoftonline.com/common/oauth2/v2.0'
const LOCK = 'cloud-login'
/** In milliseconds: a page that is frozen or has a bad network can hold the lock. */
const LONGEST = 15_000
function waiting() {
  return {
    signal: AbortSignal.timeout(LONGEST),
  }
}
/** So much of its time a login must have left. */
const LEFT = 5 * 60_000
/** In milliseconds after unlocking. Later, a window would disturb whoever types already. */
const SOON = 5_000

export type SignInProblem = 'closed' | 'notAllowed' | StorageProblem

interface SignedIn { login: Login, account: Account }

/** Then what the browser answers says nothing about the user. */
let isClosing = false
addEventListener('pagehide', () => isClosing = true)
// The browser kept the page for its back button.
addEventListener('pageshow', () => isClosing = false)

checkFirst(async () => await platform.permissions.maySend?.() ?? true)

async function readLogins(): Promise<Record<string, Login>> {
  const { [LOGINS]: logins } = await platform.session.get<Record<string, Record<string, Login>>>(LOGINS)
  return logins ?? {}
}

/** Under the lock. `null`: forgets it. */
async function keep(account: Account, login: Login | null): Promise<void> {
  const { [accountKey(account)]: _, ...logins } = await readLogins()
  await platform.session.set({
    [LOGINS]: login
      ? { ...logins, [accountKey(account)]: login }
      : logins,
  })
  await saveLogin(account, login)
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
async function visit(type: CloudType, page: string, query: Record<string, string>, way: SignInWay, name: string | null): Promise<URLSearchParams | null> {
  await checkReach()
  const state = crypto.getRandomValues(new Uint8Array(16)).toHex()
  const address = `${page}?${new URLSearchParams({
    ...query,
    redirect_uri: platform.signIn.returnAddress(type),
    state,
    ...(name && { login_hint: name }),
    ...(way !== 'window'
      ? { prompt: 'none' }
      : !name && { prompt: 'select_account' }),
  })}`
  const back = await platform.signIn.visit(address, way).catch(() => undefined)
  if (typeof back !== 'string') {
    if (isClosing)
      throw new StorageError('busy')
    if (back === undefined || ((way === 'brief' || !platform.signIn.prepare) && !navigator.onLine))
      throw new StorageError('offline')
    return null
  }
  const given = new URLSearchParams(URL.parse(back)?.hash.slice(1))
  return given.get('state') === state
    ? given
    : null
}

type Ask = (client: string, way: SignInWay, name: string | null) => Promise<SignedIn | 'notAllowed' | null>

const askGoogle: Ask = async (client, way, name) => {
  const asked = Date.now()
  const given = await visit('googleDrive', GOOGLE_PAGE, { client_id: client, response_type: 'token', scope: SCOPE }, way, name)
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

function microsoftScope(): string {
  return `openid profile ${ONEDRIVE_SCOPE}${platform.isWebsite
    ? ' offline_access'
    : ''}`
}

/** `null`: Microsoft takes this code, or this renewal, no more. Signing in again helps. */
async function microsoftToken(form: Record<string, string>, waitMs?: number): Promise<Answer | null> {
  const answer = await send({
    method: 'POST',
    url: `${MICROSOFT}/token`,
    headers: { 'content-type': 'application/x-www-form-urlencoded' },
    body: `${new URLSearchParams(form)}`,
    most: 64 * 1024,
    waitMs,
  })
  const { status } = answer
  if (status === 400)
    return null
  if (status !== 200) {
    throw new StorageError(status === 429 || status >= 500
      ? 'busy'
      : 'notStorage')
  }
  return answer
}

/** Without a window. It is the login of the same account. */
async function renew(client: string, renewal: string): Promise<Login | null> {
  const asked = Date.now()
  const answer = await microsoftToken({
    client_id: client,
    grant_type: 'refresh_token',
    refresh_token: renewal,
    scope: microsoftScope(),
  }, LONGEST)
  if (!answer)
    return null
  const { access_token: token, expires_in: seconds, refresh_token: next } = jsonOf(answer) ?? {}
  if (typeof token !== 'string' || !token)
    throw new StorageError('notStorage')
  return {
    ...loginIn(token, seconds, asked),
    renewal: typeof next === 'string' && next
      ? next
      : renewal,
  }
}

const askMicrosoft: Ask = async (client, way, name) => {
  const asked = Date.now()
  const verifier = crypto.getRandomValues(new Uint8Array(32)).toBase64({ alphabet: 'base64url', omitPadding: true })
  const challenge = new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(verifier)))
  const scope = microsoftScope()
  const given = await visit('oneDrive', `${MICROSOFT}/authorize`, {
    client_id: client,
    response_type: 'code',
    response_mode: 'fragment',
    scope,
    code_challenge: challenge.toBase64({ alphabet: 'base64url', omitPadding: true }),
    code_challenge_method: 'S256',
  }, way, name)
  const code = given?.get('code')
  if (!code)
    return null
  const answer = await microsoftToken({
    client_id: client,
    grant_type: 'authorization_code',
    code,
    redirect_uri: platform.signIn.returnAddress('oneDrive'),
    code_verifier: verifier,
    scope,
  })
  if (!answer)
    return null
  const { access_token: token, id_token: id, expires_in: seconds, scope: scopes, refresh_token: renewal } = jsonOf(answer) ?? {}
  const account = typeof id === 'string'
    ? accountOf(id)
    : null
  if (typeof token !== 'string' || !token || !account)
    throw new StorageError('notStorage')
  if (typeof scopes !== 'string' || !hasScope(scopes.replaceAll('https://graph.microsoft.com/', ''), ONEDRIVE_SCOPE))
    return 'notAllowed'
  return {
    login: {
      ...loginIn(token, seconds, asked),
      ...(platform.isWebsite && typeof renewal === 'string' && renewal && { renewal }),
    },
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

async function ask(type: CloudType, way: SignInWay, name: string | null): ReturnType<Ask> {
  const client = platform.signIn.clients[type]
  if (!client)
    return null
  return await (type === 'googleDrive'
    ? askGoogle
    : askMicrosoft)(client, way, name)
}

/** How many windows are open, or have given an answer that is not saved yet. */
let windows = 0
async function inWindow<T>(run: () => Promise<T>): Promise<T> {
  windows++
  try {
    return await run()
  }
  finally {
    windows--
  }
}

/**
 * With the window of the service, so only after a click. `needed`: the account of a vault. Then whoever signs in to
 * another one is told so, and nothing is kept.
 */
export async function signIn(type: CloudType, needed: Account | null): Promise<Account | { why: SignInProblem }> {
  return await inWindow(() => signInNow(type, needed))
}
async function signInNow(type: CloudType, needed: Account | null): ReturnType<typeof signIn> {
  let given
  try {
    given = await ask(type, 'window', needed?.name || null)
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
  try {
    await navigator.locks.request(LOCK, waiting(), () => keep(account, login))
  }
  catch (error) {
    if ((error as Error).name === 'TimeoutError')
      return { why: 'busy' }
    throw error
  }
  return account
}

function isGood(login: Login, ended: string | null): boolean {
  return login.token !== ended && login.until - LEFT > Date.now()
}

/** For the vault worker, and never with a window. `ended`: what the service does not take any more. */
export async function loginFor(account: Account, ended: string | null): Promise<GivenLogin> {
  // Several vaults and pages can ask at once.
  return await navigator.locks.request(LOCK, waiting(), async (): Promise<GivenLogin> => {
    const known = (await readLogins())[accountKey(account)]
    if (known && isGood(known, ended)) {
      // For a vault that was connected after signing in.
      await saveLogin(account, known)
      return { token: known.token }
    }
    const saved = await savedLogin(account)
    if (saved && isGood(saved, ended)) {
      await keep(account, saved)
      return { token: saved.token }
    }
    let given
    try {
      // Of the newer one: it can be only in this page, or from another one.
      const [newer, older] = (known?.until ?? 0) > (saved?.until ?? 0)
        ? [known, saved]
        : [saved, known]
      const renewal = newer?.renewal ?? older?.renewal
      const client = platform.signIn.clients[account.type]
      const renewed = renewal && client
        ? await renew(client, renewal)
        : null
      if (renewed) {
        await keep(account, renewed)
        return { token: renewed.token }
      }
      // Or the button “Sign in” would find it again, and open no window.
      if (known || saved)
        await keep(account, null)
      given = await ask(account.type, 'hidden', account.name || null)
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
  }).catch((error: Error): GivenLogin => {
    if (error.name === 'TimeoutError')
      return { why: 'busy' }
    throw error
  })
}

/**
 * For a website, right after the click or key that unlocked a vault: the browser still lets it open a window then. Gives
 * whether there is a new login. If somebody has to be asked, it does not try again until the user has signed in.
 */
export async function renewBriefly(account: Account): Promise<boolean> {
  if (!platform.isWebsite || !navigator.onLine)
    return false
  const unlocked = Date.now()
  const given = await loginFor(account, null)
  if ('token' in given || given.why !== 'signIn' || await wantsToAsk(account))
    return false
  // With `cancel`, the user is about to sign in. Without a need, they have locked the vault again.
  if (!navigator.userActivation?.isActive || Date.now() - unlocked > SOON || windows || platform.signIn.cancel || !isNeeded(account))
    return false
  return await inWindow(() => renewInWindow(account))
}
async function renewInWindow(account: Account): Promise<boolean> {
  let result
  try {
    result = await ask(account.type, 'brief', account.name || null)
  }
  // Nobody knows what they would say.
  catch {
    return false
  }
  if (!result || result === 'notAllowed' || result.account.id !== account.id) {
    await navigator.locks.request(LOCK, waiting(), async () => {
      // Meanwhile the user can have signed in, also in another page.
      const logins = [(await readLogins())[accountKey(account)], await savedLogin(account)]
      if (!logins.some(login => login && isGood(login, null)))
        await noteAsks(account)
    }).catch(() => {})
    return false
  }
  const { login } = result
  return await navigator.locks.request(LOCK, waiting(), async () => {
    // Locked meanwhile
    if (!isNeeded(account))
      return false
    await keep(account, login)
    return true
  }).catch(() => false)
}

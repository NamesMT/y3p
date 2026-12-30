import type { CloudType } from '@local/ui'
import type { Answer, Request } from './http'
import type { StorageProblem } from './storage'
import { send } from './http'
import { StorageError } from './storage'

/** At a service where each device signs in by itself. */
export interface Account {
  type: CloudType
  id: string
  /** For people. */
  name: string
}

/** Gives a login, for an hour at most. `ended`: one that the storage refused, so another one is wanted. */
export type Login = (ended: string | null) => Promise<string>

/** `signIn`: only the user can help. Anything else passes. */
export type GivenLogin = { token: string } | { why: StorageProblem }

type Ask = (account: Account, ended: string | null) => Promise<GivenLogin>

let ask: Ask = async () => ({ why: 'signIn' })

/** The worker asks its page, because a worker cannot sign in. */
export function askForLogins(how: Ask): void {
  ask = how
}

export function loginOf(account: Account): Login {
  return async (ended) => {
    // A page that is just closing, such as the popup, does not answer any more. That says nothing about the login.
    const given = await ask(account, ended).catch(() => ({ why: 'busy' } as const))
    if ('why' in given)
      throw new StorageError(given.why)
    return given.token
  }
}

/** Requests with the login of the user. */
export class Session {
  #token: string | null = null
  constructor(private readonly login: Login, readonly signal?: AbortSignal) {}

  async token(): Promise<string> {
    return this.#token ??= await this.login(null)
  }

  /** Asks once more if the login has ended. */
  async send(request: Omit<Request, 'signal'>): Promise<Answer> {
    for (let again = false; ; again = true) {
      const token = await this.token()
      const answer = await send({
        ...request,
        headers: { ...request.headers, authorization: `Bearer ${token}` },
        signal: this.signal,
      })
      if (answer.status !== 401 || again)
        return answer
      this.#token = await this.login(token)
    }
  }
}

import type { LineProblem } from './line'
import type { Fields, Values } from './page'
import { websiteAddress } from '@y3p/core'
import { LineError, openLine } from './line'

export type FillResult
  = | { state: 'filled' }
  /** `choose` gave nothing. */
    | { state: 'notChosen' }
    | { state: 'noFields' }
  /** There is nothing to fill but perhaps in a frame of this other host. */
    | { state: 'foreignFrame', host: string }
  /** The page has an address without `https`. */
    | { state: 'notSecure' }
    | { state: LineProblem }

/**
 * Looks at the page of a tab and fills it. `choose` gets the origin, which comes from Chrome, and gives the
 * values of an entry that covers exactly this one: see `matching`. Nothing is submitted.
 */
export async function fill(
  tabId: number,
  choose: (origin: string, fields: Fields) => Values | null | Promise<Values | null>,
  target = '',
): Promise<FillResult> {
  let line
  try {
    line = await openLine(tabId, target)
    const { origin, fields } = line
    if (websiteAddress(origin) !== origin) {
      return {
        state: origin.startsWith('http://')
          ? 'notSecure'
          : 'notAllowed',
      }
    }
    if (!fields.login && !fields.code) {
      const [host] = fields.foreign
      return host
        ? { state: 'foreignFrame', host }
        : { state: 'noFields' }
    }
    const chosen = await choose(origin, fields)
    if (!chosen)
      return { state: 'notChosen' }
    const values = needed(chosen, fields)
    const filled = values
      ? await line.fill(values)
      : 0
    if (filled === null)
      return { state: 'noAnswer' }
    return {
      state: filled
        ? 'filled'
        : 'noFields',
    }
  }
  catch (error) {
    if (error instanceof LineError)
      return { state: error.problem }
    throw error
  }
  finally {
    line?.close()
  }
}

/** Only what the page has a field for: one that asks for the account first does not get the password. */
function needed(values: Values, fields: Fields): Values | null {
  if ('code' in values) {
    return fields.code
      ? values
      : null
  }
  const password = fields.password
    ? values.password
    : null
  return fields.login && (values.account || password)
    ? { account: values.account, password }
    : null
}

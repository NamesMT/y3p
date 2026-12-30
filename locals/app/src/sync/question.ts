// While a page asks the user which entries stay, no other round of the vault may end: `spec/merging.md`, section 8.
// With one more entry here, the same removals could be few enough to need no question. The page holds a Web Lock for
// that, so it is over when the page closes. Whoever holds the upload lock looks at it, and lets go of that again.

const nameOf = (number: number): string => `question-${number}`

/**
 * Before the round that asks. Gives what ends it, or `null` if another page asks already: a new round would not have
 * to ask again, and the entries would go.
 */
export function takeQuestion(number: number): Promise<(() => void) | null> {
  const { promise, resolve, reject } = Promise.withResolvers<(() => void) | null>()
  navigator.locks.request(nameOf(number), { ifAvailable: true }, (lock) => {
    if (!lock)
      return resolve(null)
    const { promise: over, resolve: end } = Promise.withResolvers<void>()
    resolve(end)
    return over
  }).catch(reject)
  return promise
}

export async function isAsked(number: number): Promise<boolean> {
  const { held } = await navigator.locks.query()
  return held!.some(({ name, mode }) => name === nameOf(number) && mode === 'exclusive')
}

/** Resolves once no page asks any more. */
export async function untilAnswered(number: number, signal: AbortSignal): Promise<void> {
  await navigator.locks.request(nameOf(number), { mode: 'shared', signal }, () => {})
}

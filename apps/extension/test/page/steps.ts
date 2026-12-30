import type { Step } from '@local/app/store/second'

// Where the tests stop a module: see `Step`. One set for each worker.

/** The steps so far, with a number from the second time on. At `stopAt`, everything stands still. */
let steps: string[] = []
let stopAt: string | undefined
let goOn = (): void => {}
const counts = new Map<string, number>()

export const step: Step = async (what) => {
  const count = (counts.get(what) ?? 0) + 1
  counts.set(what, count)
  const name = count > 1
    ? `${what}, ${count}`
    : what
  steps.push(name)
  if (name === stopAt)
    await new Promise<void>(resolve => goOn = resolve)
}

export const stops = {
  stop(at?: string): void {
    stopAt = at
    steps = []
    counts.clear()
  },
  steps: () => steps,
  goOn: () => goOn(),
}

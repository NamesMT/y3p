import type { UploadJob } from '@local/app/sync/handover'

// The popup closes at any moment, and its vault worker with it. So the background worker sends the file for it: see
// `background/upload.ts`.

export const PORT = 'upload'

/** For it to start, and to say that it waits for the upload lock. */
const START_LIMIT = 2000

/** `waiting`: it has asked for the upload lock. `done`: it has let go of it, whatever came of it. */
export type FromBackground = 'waiting' | 'done'

/** Whoever has the upload lock keeps it until this has an answer. `false`: nobody took the job. */
export function handOver(job: UploadJob, done: () => void): Promise<boolean> {
  const { promise, resolve } = Promise.withResolvers<boolean>()
  const port = chrome.runtime.connect({ name: PORT })
  let isTaken = false
  const timer = setTimeout(() => {
    // It could still begin, but only with the lock, and then nothing is as the job says.
    port.disconnect()
    resolve(false)
  }, START_LIMIT)
  const end = () => {
    clearTimeout(timer)
    if (isTaken)
      done()
    resolve(false)
  }
  port.onMessage.addListener((said: FromBackground) => {
    if (said === 'done') {
      port.disconnect()
      end()
      return
    }
    clearTimeout(timer)
    isTaken = true
    resolve(true)
  })
  port.onDisconnect.addListener(end)
  port.postMessage(job)
  return promise
}

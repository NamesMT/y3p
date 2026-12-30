import type { Found, ImportErrorCode } from '@y3p/import'
import type { Box } from './decode'
import { platform } from '../platform'

/** In milliseconds, for `readOnce`. A picture made for it can keep the reader busy for more than 20 seconds. */
export const PICTURE_LIMIT = 5000
/** Hashing the password of a file takes some of it. */
export const FILE_LIMIT = 30_000
const FRAME_LIMIT = 1000

/** What codes are read for. Those of the other kind are only named, and what is in them stays in the worker. */
export interface Reads {
  login: Read
  kit: KitCode
}

/** Finds the codes in a picture, and reads what is in them. */
export interface PictureJob<W extends keyof Reads = 'login'> {
  type: 'picture'
  want: W
  /** `page`: a shot of a web page. `file`: what the user opened or pasted, which can also be a photo. */
  from: 'page' | 'file'
  /** PNG, JPEG, GIF or WebP, up to 32 MiB and 7680 x 4320 pixels. */
  picture: Uint8Array<ArrayBuffer> | Blob
  /** Reads only this part. */
  box?: Box
}

export interface TextJob {
  type: 'text'
  text: Uint8Array<ArrayBuffer>
}

export interface FileJob {
  type: 'file'
  file: Blob
  /** That of the file, in UTF-8. */
  password: Uint8Array<ArrayBuffer> | null
}

/** Starts the module, so that the first frame does not have to wait for it. */
interface LoadJob {
  type: 'load'
}

interface FrameJob<W extends keyof Reads> {
  type: 'frame'
  want: W
  frame: VideoFrame
}

export type Job = PictureJob<keyof Reads> | TextJob | FileJob | LoadJob | FrameJob<keyof Reads>

export type Problem
  = | ImportErrorCode
  /** It took longer than the limit. */
    | 'TimeOver'
  /** Chrome cannot read the file, for example because it is gone. */
    | 'FileUnreadable'

export type Read = { found: Found } | { problem: Problem }

/** The text of a code that looks like that of a recovery kit. Only the core can check it. */
export type KitCode = { kit: Uint8Array<ArrayBuffer> } | { problem: 'NotKit' }

/** What is in each code. A code with something else than a login has the problem `NotRecognised`. */
export type Codes<W extends keyof Reads = 'login'> = { codes: Reads[W][] } | { problem: Problem }

/**
 * Does one job in a worker of its own, which ends after it or after the limit: what it reads can be hostile,
 * and leaves secrets in the memory of the worker. The worker gets copies: the caller wipes its own bytes.
 *
 * It only throws the reason of the signal, which ends the worker at once.
 */
export function readOnce<W extends keyof Reads>(job: PictureJob<W>, limitMs: number, signal?: AbortSignal): Promise<Codes<W>>
export function readOnce(job: TextJob | FileJob, limitMs: number, signal?: AbortSignal): Promise<Read>
export async function readOnce(job: Job, limitMs: number, signal?: AbortSignal): Promise<object> {
  signal?.throwIfAborted()
  const worker = platform.startWorker('import')
  try {
    return await ask(worker, job, limitMs, signal)
  }
  finally {
    worker.terminate()
  }
}

/** The answer of the worker, or a problem if none comes in time. Throws only the reason of the signal. */
async function ask(worker: Worker, job: Job, limitMs: number, signal?: AbortSignal): Promise<any> {
  const { promise, resolve, reject } = Promise.withResolvers<unknown>()
  worker.onmessage = ({ data }) => resolve(data)
  // It answers with its failures. This is for what it could not catch.
  worker.onerror = () => resolve({ problem: 'ImportStopped' })
  const timer = setTimeout(resolve, limitMs, { problem: 'TimeOver' })
  const stop = () => reject(signal!.reason)
  signal?.addEventListener('abort', stop)
  try {
    worker.postMessage(job, job.type === 'frame'
      ? [job.frame]
      : [])
    return await promise
  }
  finally {
    clearTimeout(timer)
    signal?.removeEventListener('abort', stop)
  }
}

export interface FrameReader<W extends keyof Reads> {
  /** Starts a worker if there is none. `false` if that fails. */
  start: () => Promise<boolean>
  /**
   * Gives the codes in a frame, without those that the last frame with a code had too. After a frame that took
   * longer than a second or stopped the worker, that is none, and the next one needs a new worker.
   */
  read: (frame: VideoFrame) => Promise<Reads[W][]>
  end: () => void
}

/** Reads the frames of one scan with the camera, one after the other, in one worker. */
export function readFrames<W extends keyof Reads>(want: W, signal: AbortSignal): FrameReader<W> {
  let worker: Worker | null = null
  function end(): void {
    worker?.terminate()
    worker = null
  }
  return {
    async start() {
      if (worker)
        return true
      worker = platform.startWorker('import')
      const answer: Codes<W> = await ask(worker, { type: 'load' }, PICTURE_LIMIT, signal)
      return 'codes' in answer
    },
    async read(frame) {
      const answer: Codes<W> = await ask(worker!, { type: 'frame', want, frame }, FRAME_LIMIT, signal)
      if ('codes' in answer)
        return answer.codes
      end()
      return []
    },
    end,
  }
}

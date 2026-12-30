import type { Bytes, Importer } from '@y3p/import'
import type { Codes, FileJob, Job, KitCode, PictureJob, Problem, Read, Reads, TextJob } from './reader'
import { ImportError, loadImport } from '@y3p/import'
import { isSame } from '../bytes'
import { decode } from './decode'

// Reads pictures and the files of other apps. These can be hostile, so it never gets anything of a vault.
// The app gives this file a policy of its own: no network, nothing of Chrome, and none of our storage.
// `readOnce` starts it for one job, and `readFrames` for the frames of one scan.

/** From an app whose policy lets this worker load nothing. It can come after the first job. */
export interface GivenModule {
  /** `null`: the page has none either. */
  module: WebAssembly.Module | null
}

const MAX_BYTES = 32 * 1024 * 1024

/** Answers every job. `waits`: the page sends a `GivenModule`. */
export function serve(waits = false): void {
  const given = Promise.withResolvers<WebAssembly.Module | undefined>()
  if (!waits)
    given.resolve(undefined)
  addEventListener('message', async ({ data }: MessageEvent<Job | GivenModule>) => {
    if ('module' in data)
      given.resolve(data.module ?? undefined)
    else
      postMessage(await answer(data, given.promise))
  })
}

/** An error in here would never reach the page by itself, so every one becomes an answer. */
async function answer(job: Job, module: Promise<WebAssembly.Module | undefined>): Promise<Codes<keyof Reads> | Read> {
  try {
    const importer = await loadImport(await module)
    switch (job.type) {
      case 'load':
        return { codes: [] }
      case 'picture':
        return {
          codes: readCodes(importer, await findInPicture(importer, job), job.want),
        }
      case 'frame':
        return {
          codes: readCodes(importer, onlyNew(await findInFrame(importer, job.frame)), job.want),
        }
      default:
        return { found: await readFound(importer, job) }
    }
  }
  catch (error) {
    return {
      problem: problemOf(error),
    }
  }
}

async function readFound(importer: Importer, job: TextJob | FileJob) {
  return job.type === 'text'
    ? importer.readText(job.text)
    : importer.readFile(await bytesOf(job.file), job.password)
}

async function findInPicture(importer: Importer, { from, picture, box }: PictureJob<keyof Reads>): Promise<Bytes[]> {
  const { data, width, height } = await decode(await bytesOf(picture), box)
  const codes = importer.readPicture(data, width, height, 'page')
  return codes.length || from === 'page'
    ? codes
    : importer.readPicture(data, width, height, 'camera')
}

/** The usual formats of cameras. Their first plane has one byte of brightness for each pixel. */
const WITH_BRIGHTNESS = ['I420', 'I422', 'I444', 'NV12']

async function findInFrame(importer: Importer, frame: VideoFrame): Promise<Bytes[]> {
  try {
    const { width, height } = frame.visibleRect!
    if (WITH_BRIGHTNESS.includes(frame.format!)) {
      const planes = new Uint8Array(frame.allocationSize())
      const [{ offset, stride }] = await frame.copyTo(planes) as [PlaneLayout]
      return importer.readFrame(planes.subarray(offset), width, height, stride)
    }
    const context = new OffscreenCanvas(width, height).getContext('2d', { willReadFrequently: true })!
    context.drawImage(frame, 0, 0, width, height)
    return importer.readPicture(context.getImageData(0, 0, width, height).data, width, height, 'camera')
  }
  finally {
    frame.close()
  }
}

let last: Bytes[] = []

/** A code stays before the camera for many frames, and some of them are blurred. It counts once. */
function onlyNew(codes: Bytes[]): Bytes[] {
  const before = last
  if (codes.length)
    last = codes
  return codes.filter(code => !before.some(one => isSame(one, code)))
}

function readCodes(importer: Importer, codes: Bytes[], want: keyof Reads): (Read | KitCode)[] {
  return codes.map((code) => {
    const read = readCode(importer, code)
    if (want === 'login')
      return read
    return 'problem' in read && read.problem === 'RecoveryKit'
      ? { kit: code }
      : { problem: 'NotKit' }
  })
}

function readCode(importer: Importer, code: Bytes): Read {
  try {
    return {
      found: importer.readText(code),
    }
  }
  catch (error) {
    const problem = problemOf(error)
    // The others cannot be read any more either.
    if (problem === 'ImportStopped')
      throw error
    return { problem }
  }
}

async function bytesOf(source: Uint8Array<ArrayBuffer> | Blob): Promise<Uint8Array<ArrayBuffer>> {
  const size = source instanceof Blob
    ? source.size
    : source.length
  if (size > MAX_BYTES)
    throw new ImportError('TooLarge')
  return source instanceof Blob
    ? new Uint8Array(await source.arrayBuffer())
    : source
}

function problemOf(error: unknown): Problem {
  if (error instanceof ImportError)
    return error.code
  // From `Blob.arrayBuffer`
  return error instanceof DOMException && ['NotReadableError', 'NotFoundError'].includes(error.name)
    ? 'FileUnreadable'
    : 'ImportStopped'
}

import type { Reads } from './reader'
import { readFrames } from './reader'

export type CameraEnd
  /** `take` had what it wanted. */
  = | 'read'
  /** The user left the tab, or the camera is gone. */
    | 'stopped'
  /** The user or the computer does not allow it. */
    | 'refused'
  /** There is no camera. */
    | 'none'
  /** It did not start, usually because another program has it. */
    | 'inUse'
  /** The import worker does not start. */
    | 'failed'

/**
 * Scans with the camera until `take` says that it has everything. `show` gets what the camera sees, for a
 * `<video>`. `take` does not get a code again while it stays there, or if it goes away and comes back without
 * another one between. So to forget what was scanned and start again, end this scan and start a new one.
 *
 * The camera is on only until this ends. It throws only the reason of the signal, which the page gives for
 * Stop, when the user goes elsewhere in it, and to lock. Then it ends at once, also while Chrome still asks.
 */
export async function camera<W extends keyof Reads>(
  want: W,
  show: (stream: MediaStream) => void,
  take: (codes: Reads[W][]) => boolean,
  signal: AbortSignal,
): Promise<CameraEnd> {
  signal.throwIfAborted()
  const opening = navigator.mediaDevices.getUserMedia({
    video: {
      // On a phone, the one on its back
      facingMode: 'environment',
      width: { ideal: 1920 },
      height: { ideal: 1080 },
      frameRate: { ideal: 15 },
    },
  })
  let stream: MediaStream
  try {
    stream = await orStop(opening, signal)
  }
  catch (error) {
    // Nobody can take back the question of Chrome, so the camera may still come.
    opening.then(turnOff, () => {})
    signal.throwIfAborted()
    return whyNot(error)
  }

  const gone = new AbortController()
  const isOver = AbortSignal.any([signal, gone.signal])
  const leave = () => gone.abort()
  const reader = readFrames(want, isOver)
  const video = document.createElement('video')
  try {
    // The user may have left the tab while Chrome asked. No event comes for that any more.
    if (document.hidden)
      return 'stopped'
    document.addEventListener('visibilitychange', leave)
    stream.getVideoTracks()[0]!.addEventListener('ended', leave)
    show(stream)
    video.muted = true
    video.srcObject = stream
    await orStop(video.play(), isOver)
    while (true) {
      if (!await reader.start())
        return 'failed'
      // This never comes in a hidden tab.
      await orStop(new Promise(resolve => video.requestVideoFrameCallback(resolve)), isOver)
      const codes = await reader.read(new VideoFrame(video))
      if (codes.length && take(codes))
        return 'read'
    }
  }
  catch (error) {
    if (gone.signal.aborted)
      return 'stopped'
    throw error
  }
  finally {
    turnOff(stream)
    video.srcObject = null
    document.removeEventListener('visibilitychange', leave)
    reader.end()
  }
}

function turnOff(stream: MediaStream): void {
  stream.getTracks().forEach(track => track.stop())
}

function whyNot(error: unknown): CameraEnd {
  switch ((error as DOMException).name) {
    case 'NotAllowedError':
      return 'refused'
    case 'NotFoundError':
      return 'none'
    default:
      return 'inUse'
  }
}

/** The same promise, but it throws the reason of the signal as soon as that comes. */
async function orStop<T>(promise: Promise<T>, signal: AbortSignal): Promise<T> {
  const { promise: stopped, reject } = Promise.withResolvers<never>()
  const stop = () => reject(signal.reason)
  signal.addEventListener('abort', stop)
  try {
    signal.throwIfAborted()
    return await Promise.race([promise, stopped])
  }
  finally {
    signal.removeEventListener('abort', stop)
  }
}

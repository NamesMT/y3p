import type { Typed } from '../vault/protocol'
import type { CameraEnd } from './camera'
import type { KitCode, Problem } from './reader'
import { camera } from './camera'
import { PICTURE_LIMIT, readOnce } from './reader'

// The one place where a key may come out of the import worker. What these give looks like the code of a
// recovery kit, and is a `Typed` as if somebody had typed it: the vault worker checks it with `Core.readKit`
// and wipes it. The caller never shows it. A strict kit needs the password too, and without one the worker says
// `InvalidValue`. So for a second try, the page gives a copy first, and wipes its own.

type Kit = Extract<Typed, { kit: Uint8Array }>

/** From a picture that the user opened or pasted. Throws only the reason of the signal. */
export async function readKitPicture(
  picture: Blob,
  signal?: AbortSignal,
): Promise<Kit | { problem: Problem | 'NoCode' | 'NotKit' }> {
  const read = await readOnce({
    type: 'picture',
    want: 'kit',
    from: 'file',
    picture,
  }, PICTURE_LIMIT, signal)
  if ('problem' in read)
    return read
  return onlyKit(read.codes) ?? read.codes[0] ?? { problem: 'NoCode' }
}

/** With the camera: see there. `refuse` is called for a code that is no recovery kit, and the scan goes on. */
export async function readKitCamera(
  show: (stream: MediaStream) => void,
  refuse: () => void,
  signal: AbortSignal,
): Promise<Kit | { end: Exclude<CameraEnd, 'read'> }> {
  let found: ReturnType<typeof onlyKit>
  const end = await camera('kit', show, (codes) => {
    found = onlyKit(codes)
    if (!found)
      refuse()
    return found !== undefined
  }, signal)
  return end === 'read'
    ? found!
    : { end }
}

/** The first kit. If there are more, such as an old one beside it, the caller never sees them: wiped here. */
function onlyKit(codes: KitCode[]): Kit | undefined {
  const [first, ...others] = codes.filter(code => 'kit' in code)
  others.forEach(({ kit }) => kit.fill(0))
  return first
}

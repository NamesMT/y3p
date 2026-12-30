import { serve } from '@local/app/vault/serve'
import { step, stops } from './steps'

// The vault worker, which the tests can stop at each step of a save: see `stoppable` in `main.ts`.

declare global {
  // eslint-disable-next-line vars-on-top
  var vaultStops: typeof stops
}

globalThis.vaultStops = stops
if (location.hash)
  stops.stop(decodeURIComponent(location.hash.slice(1)))
serve(step)

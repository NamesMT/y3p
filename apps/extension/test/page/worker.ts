import * as core from '@y3p/core'
import { backups } from './backups'
import { keys } from './keys'
import { long } from './long'
import { storeTests } from './store'

declare global {
  // eslint-disable-next-line vars-on-top
  var workerModules: typeof loaded
}

const loaded = {
  core,
  store: storeTests,
  backups,
  keys,
  long,
}
globalThis.workerModules = loaded

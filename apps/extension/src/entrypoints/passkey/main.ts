import { start } from '@local/app/start'
import { platform } from '../../platform'
import Passkey from '../../site-passkeys/Passkey.vue'
import { readCall } from '../../site-passkeys/waiting'

// The address has only the id of the request.
readCall(location.hash.slice(1)).then(waiting => waiting
  ? start(platform, Passkey, { waiting })
  // Nobody waits for it any more.
  : close())

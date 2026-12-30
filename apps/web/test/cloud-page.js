import { valuesInMemory } from '@local/app/memory'
import { usePlatform } from '@local/app/platform'
import { CLOUD_ADDRESS } from '@local/app/sync/names'
import { withPermission } from '@local/app/sync/permission'
import { loginFor, signIn } from '@local/app/sync/sign-in'
import { signIn as web } from '../src/sign-in'

usePlatform({
  local: valuesInMemory(),
  session: valuesInMemory(),
  permissions: {
    ask: async () => true,
    has: async () => true,
    keep: async () => {},
  },
  signIn: web,
})
const open = window.open
let clicking = false
window.open = (...args) => {
  if (!clicking)
    throw new Error('Outside the click')
  return open(...args)
}
document.onclick = async ({ target }) => {
  const type = target.id
  if (type === 'cancel')
    return web.cancel()
  clicking = true
  const result = withPermission(CLOUD_ADDRESS[type], () => signIn(type, null))
  clicking = false
  const account = await result
  if ('why' in account) {
    document.title = account.why
    return
  }
  const login = await loginFor(account, null)
  if (account.type === type && account.name === 'ana@mail.example' && login.token)
    document.title = (await loginFor(account, login.token)).why
}

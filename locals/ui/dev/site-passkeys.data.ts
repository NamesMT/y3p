export const requests = [
  'signIn',
  'choose',
  'frame',
  'working',
  'failed',
  'long',
] as const
export const creations = [
  'create',
  'companion',
  'earlier',
  'saving',
  'notSaved',
] as const
export const endings = ['time', 'pageGone', 'savedOnly'] as const
export const popup = [
  'signIn',
  'ready',
  'reload',
  'missed',
  'other',
] as const
/** What the popup says about a login that was typed */
export const logins = [
  'unlock',
  'known',
  'new',
  'choose',
] as const
export const dialogs = [
  'lockPasskey',
  'lockLogin',
  'verify',
  'related-verify',
]

export const passkeyStates = [
  ...requests,
  ...creations,
  ...endings,
  'exists',
  'locked',
  'related-locked',
  'related-signIn',
  'related-popup-signIn',
  'related-create',
  'signal-missing',
  'signal-details',
  ...logins.map(state => `login-${state}`),
  ...popup.map(state => `popup-${state}`),
  ...dialogs,
  'entry',
  'login',
  'both',
  'unknown',
  'list',
  'form',
  'loginForm',
  'lockedForm',
  'trash',
  'settings',
  'enabled',
  'refused',
]

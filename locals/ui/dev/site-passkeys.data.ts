export const requests = [
  'signIn',
  'choose',
  'required',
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

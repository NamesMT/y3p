import type { FormValues } from '../model'

/** What a form for a new entry starts with. */
export function newValues(): FormValues {
  return {
    name: '',
    account: '',
    secret: '',
    algorithm: 'sha1',
    digits: 6,
    period: 30,
    websites: [],
    expiresOn: null,
    icon: null,
    hue: null,
    notes: '',
    recoveryCodes: '',
  }
}

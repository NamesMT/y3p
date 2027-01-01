/** What somebody typed to sign in, sign up or change a password */
export interface Login {
  /** `null` if the page shows none */
  account: string | null
  password: string
  /** Of a new account, or in place of an old one */
  isNew: boolean
}

export interface Typed {
  origin: string
  /** Whether there is a field for a password */
  hasField: boolean
  /** Whether `login` is there, also if nobody asked for it */
  isTyped: boolean
  login: Login | null
}

/**
 * Reads the login that is typed on a page, or only says whether there is one. In doubt there is none: with two
 * different passwords, a one-time code or a payment card. Chrome can also copy this function into a page, as `page`, so
 * it uses nothing from outside. `form`: looks only there.
 */
export function readLogin(onlyWhether: boolean, form: HTMLFormElement | null = null): Typed {
  const inputsIn = (root: Document | ShadowRoot): HTMLInputElement[] => Array.from(root.querySelectorAll('*')).flatMap(element => element.shadowRoot
    ? inputsIn(element.shadowRoot)
    : element.localName === 'input'
      ? [element as HTMLInputElement]
      : [])
  function isVisible(field: HTMLInputElement): boolean {
    const { width, height } = field.getBoundingClientRect()
    return width >= 2 && height >= 2 && field.checkVisibility({ opacityProperty: true, visibilityProperty: true })
  }
  const words = (field: HTMLInputElement) => (field.getAttribute('autocomplete') ?? '').toLowerCase().split(/\s+/)
  const says = (field: HTMLInputElement, word: string) => words(field).includes(word)

  const inputs = inputsIn(document).filter(field => !form || field.form === form)
  // A button of the page may show what is in it: then it is an ordinary one.
  const isPassword = (field: HTMLInputElement) => field.type === 'password'
    || (field.type === 'text' && (says(field, 'current-password') || says(field, 'new-password')))
  const fields = inputs.filter(field => isPassword(field) && isVisible(field))
  const passwords = fields.filter(({ value }) => value)
  const beside = inputs.filter(field => field.form === passwords[0]?.form)

  function passwordOf(): Pick<Login, 'password' | 'isNew'> | null {
    const isOther = (field: HTMLInputElement) => words(field).some(word => word === 'one-time-code' || word.startsWith('cc-'))
    if (!passwords.every(field => field.form === passwords[0]!.form) || beside.some(isOther))
      return null
    const [first, second, third] = passwords
    if (!second) {
      return first
        ? {
            password: first.value,
            isNew: says(first, 'new-password'),
          }
        : null
    }
    if (!third) {
      const isChange = says(first!, 'current-password') && says(second, 'new-password')
      return isChange || first!.value === second.value
        ? { password: second.value, isNew: true }
        : null
    }
    // The old one, and the new one twice
    return passwords.length === 3 && second.value === third.value && first!.value !== second.value
      ? { password: second.value, isNew: true }
      : null
  }

  function accountOf(): string | null {
    const named = beside.filter(field => ['text', 'email', 'tel'].includes(field.type) && field.value.trim())
    // Websites hide this one when they ask for the password alone.
    const marked = ['username', 'email'].map(word => named.filter(field => says(field, word))).find(({ length }) => length)
    const account = marked
      ? marked.length === 1
        ? marked[0]
        : undefined
      : named.findLast(field => isVisible(field)
        && ['', 'on', 'off'].includes(words(field).join(' '))
        && beside.indexOf(field) < beside.indexOf(passwords[0]!))
    return account?.value.trim() ?? null
  }

  const found = passwordOf()
  const isTyped = !!found && found.password.length <= 1000
  return {
    origin: location.origin,
    hasField: fields.length > 0,
    isTyped,
    login: isTyped && !onlyWhether
      ? {
          account: accountOf(),
          ...found,
        }
      : null,
  }
}

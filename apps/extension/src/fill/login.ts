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
  /** Whether there are such fields, and nothing is in them. Not while the page asks for a one-time code: it took the password. */
  isEmpty: boolean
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

  /** One inside of an element of the page does not know the form around that. */
  function formOf(field: Element): HTMLFormElement | null {
    const { host } = field.getRootNode() as ShadowRoot
    return (field as HTMLInputElement).form ?? field.closest('form') ?? (host
      ? formOf(host)
      : null)
  }
  const isOther = (field: HTMLInputElement) => words(field).some(word => word === 'one-time-code' || word.startsWith('cc-'))

  const inputs = inputsIn(document).filter(field => !form || formOf(field) === form)
  // A button of the page may show what is in it: then it is an ordinary one.
  const isPassword = (field: HTMLInputElement) => (field.type === 'password' && !isOther(field))
    || (field.type === 'text' && (says(field, 'current-password') || says(field, 'new-password')))
  const fields = inputs.filter(field => isPassword(field) && isVisible(field))
  const passwords = fields.filter(({ value }) => value)
  const beside = inputs.filter(field => passwords[0] && formOf(field) === formOf(passwords[0]))

  function passwordOf(): Pick<Login, 'password' | 'isNew'> | null {
    if (!passwords.every(field => beside.includes(field)) || beside.some(isOther))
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

  function accountOf(isNew: boolean): string | null {
    const named = beside.filter(field => ['text', 'email', 'tel', 'hidden'].includes(field.type) && field.value.trim()
      // The page can show a password that it does not mark.
      && passwords.every(({ value }) => value !== field.value))
    // Websites hide this one when they ask for the password alone.
    const marked = ['username', 'email'].map(word => named.filter(field => says(field, word))).find(({ length }) => length)
    const others = named.filter(field => isVisible(field)
      && !isPassword(field)
      // Beside a new one, an unmarked text can be the old password, which the page shows.
      && (!isNew || field.type === 'email')
      && ['', 'on', 'off'].includes(words(field).join(' '))
      && beside.indexOf(field) < beside.indexOf(passwords[0]!))
    const emails = others.filter(({ type }) => type === 'email')
    // With several, one can be a name or a company.
    const [account, another] = marked ?? (emails.length
      ? emails
      : others)
    if (another)
      return null
    return account?.value.trim() ?? null
  }

  const found = passwordOf()
  const isTyped = !!found && found.password.length <= 1000
  return {
    origin: location.origin,
    hasField: fields.length > 0,
    isEmpty: fields.length > 0 && !passwords.length && !inputs.some(field => says(field, 'one-time-code') && isVisible(field)),
    isTyped,
    login: isTyped && !onlyWhether
      ? {
          account: accountOf(found.isNew),
          ...found,
        }
      : null,
  }
}

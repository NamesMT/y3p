/** What a page has to fill, as its script says. */
export interface Fields {
  /** For an account, a password or both */
  login: boolean
  /** One of these is for a password. */
  password: boolean
  code: boolean
  /** The hosts of visible frames that the script cannot look into */
  foreign: string[]
}

/** A login or a code, never both. */
export type Values
  = | { account: string | null, password: string | null }
    | { code: string }

/** The one message to the page. After `until` it is too late, whatever kept the page busy. */
export interface Order {
  until: number
  origin: string
  values: Values
}

/** How many fields were filled. `null`: only some of those that it should have been. */
export type Outcome = number | null

/** From where to where on the screen, in one direction */
type Span = [start: number, end: number]

/**
 * The script that goes into a page: it says which fields it sees, and fills them once. Chrome copies this
 * function as text, so it uses nothing from outside. It runs beside the scripts of the page, which cannot
 * change what it calls here, but it reads what they wrote.
 */
export function page(name: string, target = ''): void {
  const port = chrome.runtime.connect({ name })
  // Asked for, or Chrome warns in the console of the page.
  port.onDisconnect.addListener(() => void chrome.runtime.lastError)
  // Firefox leaves it open for a page that it keeps for the back button.
  addEventListener('pagehide', () => port.disconnect())

  const says = (field: HTMLInputElement, token: string) => field.autocomplete.split(' ').includes(token)
  const saysNothing = (field: HTMLInputElement) => ['', 'on', 'off'].includes(field.autocomplete)
  // Not by `autocomplete`: that is empty if one word in it is unknown.
  const isNew = (field: HTMLInputElement) => /(?:^|\s)new-password(?:\s|$)/i.test(field.getAttribute('autocomplete') ?? '')
  const isType = (field: HTMLInputElement, ...types: string[]) => types.includes(field.type)
  const inSameForm = (one: HTMLInputElement, other: HTMLInputElement) =>
    one.form === other.form && one.ownerDocument === other.ownerDocument

  function isVisible(element: Element): boolean {
    const box = element.getBoundingClientRect()
    if (!element.checkVisibility({ opacityProperty: true, visibilityProperty: true }) || box.width < 2 || box.height < 2)
      return false
    // The page itself: left of or above everything that one can scroll to
    let { right, bottom } = box
    // The parents: what they leave of the field
    let across: Span = [box.left, box.right]
    let down: Span = [box.top, box.bottom]
    let { position } = getComputedStyle(element)
    for (let parent = parentOf(element); parent; parent = parentOf(parent)) {
      // Negative in a box that scrolls from right to left or from the bottom up
      right += Math.max(0, parent.scrollLeft)
      bottom += Math.max(0, parent.scrollTop)

      const style = getComputedStyle(parent)
      // What is placed by something further out hangs out of this parent.
      const isPlacedHere = style.transform !== 'none'
        || (position === 'absolute'
          ? style.position !== 'static'
          : position !== 'fixed')
      if (!isPlacedHere || parent.matches('html, body'))
        continue
      position = style.position
      const around = parent.getBoundingClientRect()
      across = spanIn(across, style.overflowX, [around.left, around.right])
      down = spanIn(down, style.overflowY, [around.top, around.bottom])
      if (across[1] - across[0] < 2 || down[1] - down[0] < 2)
        return false
    }
    return right > 0 && bottom > 0
  }

  /** What a parent leaves of a span. One that scrolls can show it anywhere in its own. */
  function spanIn(span: Span, overflow: string, around: Span): Span {
    if (overflow === 'visible')
      return span
    return ['auto', 'scroll'].includes(overflow)
      ? around
      : [
          Math.max(span[0], around[0]),
          Math.min(span[1], around[1]),
        ]
  }

  function parentOf(element: Element): Element | null {
    return element.assignedSlot
      ?? element.parentElement
      ?? (element.getRootNode() as Partial<ShadowRoot>).host
      ?? null
  }

  /** The document of a frame, if it has the origin of this page. */
  function documentOf(frame: HTMLIFrameElement): Document | null {
    try {
      return frame.contentWindow!.origin === globalThis.origin
        ? frame.contentDocument
        : null
    }
    catch {
      return null
    }
  }

  /** All inputs that a user could type into, in their order. */
  function inputsIn(root: Document | ShadowRoot, foreign: Set<string>): HTMLInputElement[] {
    return [
      ...root.querySelectorAll('*'),
    ].flatMap((element) => {
      if (element.shadowRoot)
        return inputsIn(element.shadowRoot, foreign)
      if (!['input', 'iframe', 'frame'].includes(element.localName) || !isVisible(element))
        return []
      if (element.localName === 'input') {
        const input = element as HTMLInputElement
        return input.readOnly || input.matches(':disabled')
          ? []
          : [input]
      }
      const inside = documentOf(element as HTMLIFrameElement)
      if (inside)
        return inputsIn(inside, foreign)
      const address = URL.parse((element as HTMLIFrameElement).src)
      if (address?.host)
        foreign.add(address.host)
      return []
    })
  }

  /** In doubt, a field is left out. */
  function look() {
    const foreign = new Set<string>()
    const inputs = inputsIn(document, foreign)
    // A code can be typed into a password field too.
    const passwords = inputs.filter(field => isType(field, 'password') && !says(field, 'one-time-code'))
    const password = passwordOf(passwords)
    const code = codeOf(inputs)
    // A quick action belongs to the exact document and input that opened the popup.
    if (target) {
      const chosen = globalThis.y3pQuickTarget
      const field = chosen?.token === target
        ? chosen.field.deref()
        : undefined
      const login = field && field === password
      return {
        password: login ? password : undefined,
        account: login
          ? accountBeside(field, inputs)
          : undefined,
        code: field && code.includes(field)
          ? code
          : [],
        foreign: [],
      }
    }
    return {
      password,
      account: password
        ? accountBeside(password, inputs)
        : passwords.length === 0
          ? accountAlone(inputs)
          : undefined,
      code,
      foreign: [...foreign],
    }
  }

  function passwordOf(passwords: HTMLInputElement[]): HTMLInputElement | undefined {
    const current = passwords.length === 1
      ? passwords.filter(field => !isNew(field))
      : passwords.filter(field => says(field, 'current-password'))
    return onlyOne(current)
  }

  function onlyOne(fields: HTMLInputElement[]): HTMLInputElement | undefined {
    return fields.length === 1
      ? fields[0]
      : undefined
  }

  /** Those that say what they are. A user name goes before an email address. */
  function markedAccounts(fields: HTMLInputElement[]): HTMLInputElement[] {
    const marked = (token: string) => fields.filter(field => isType(field, 'text', 'email', 'tel') && says(field, token))
    const names = marked('username')
    return names.length
      ? names
      : marked('email')
  }

  function accountBeside(password: HTMLInputElement, inputs: HTMLInputElement[]): HTMLInputElement | undefined {
    const marked = markedAccounts(inputs.filter(field => inSameForm(field, password)))
    if (marked.length)
      return onlyOne(marked)
    return inputs
      .slice(0, inputs.indexOf(password))
      .findLast(field => inSameForm(field, password) && isType(field, 'text', 'email') && saysNothing(field))
  }

  /** On a page that asks for the account first. In a form with more to type, an email address is no login. */
  function accountAlone(inputs: HTMLInputElement[]): HTMLInputElement | undefined {
    const account = onlyOne(markedAccounts(inputs))
    const others = inputs.filter(field =>
      account && inSameForm(field, account) && isType(field, 'text', 'email', 'tel', 'number', 'url', 'date'))
    return onlyOne(others)
  }

  /** One field, or a row of boxes for one digit each */
  function codeOf(inputs: HTMLInputElement[]): HTMLInputElement[] {
    const marked = inputs.filter(field => says(field, 'one-time-code'))
    const rows = rowsOf(inputs)
    const row = rows.length === 1
      ? rows[0]!
      : []
    if (row.length && marked.every(field => row.includes(field)))
      return row
    const field = marked.length || rows.length
      ? onlyOne(marked)
      : onlyOne(inputs.filter(isForCode))
    return field && (field.maxLength === -1 || field.maxLength >= 6)
      ? [field]
      : []
  }

  function rowsOf(inputs: HTMLInputElement[]): HTMLInputElement[][] {
    const rows: HTMLInputElement[][] = []
    let last: HTMLInputElement | undefined
    for (const field of inputs) {
      const isBox = says(field, 'one-time-code') || (field.maxLength === 1 && isType(field, 'text', 'tel', 'number'))
      if (isBox && last && inSameForm(field, last))
        rows.at(-1)!.push(field)
      else if (isBox)
        rows.push([field])
      last = isBox
        ? field
        : undefined
    }
    return rows.filter(row => row.length >= 6 && row.length <= 8)
  }

  /** A field for digits whose name, id or label speaks of a code, but not of a postal code and the like */
  function isForCode(field: HTMLInputElement): boolean {
    const isNumeric = isType(field, 'number', 'tel')
      || (isType(field, 'text') && (['numeric', 'decimal'].includes(field.inputMode) || /\\d|0-9/.test(field.pattern)))
    const words = [
      field.name,
      field.id,
      field.ariaLabel,
      ...Array.from(field.labels ?? [], label => label.textContent),
    ].join(' ')
    return isNumeric
      && saysNothing(field)
      && /code|otp|2fa|mfa|token|(?:two|2).?factor/i.test(words)
      && !/zip|post|area|country|dial|promo|coupon|discount|voucher|gift|refer|invit|card|cvc|cvv|csc|sort|bank|tax|product|bar.?code|qr/i.test(words)
  }

  function fill(values: Values): Outcome {
    const { account, password, code } = look()
    const wanted: [HTMLInputElement | undefined, string][] = []
    if ('code' in values) {
      if (code.length === 1 && (code[0]!.maxLength === -1 || code[0]!.maxLength >= values.code.length))
        wanted.push([code[0], values.code])
      else if (code.length === values.code.length)
        wanted.push(...code.map((box, index): [HTMLInputElement, string] => [box, values.code[index]!]))
    }
    else {
      if (values.account && account)
        wanted.push([account, values.account])
      if (values.password)
        wanted.push([password, values.password])
    }
    const filled = wanted.filter(([field, value]) => field && put(field, value)).length
    return filled === 0 || filled === wanted.length
      ? filled
      : null
  }

  function put(field: HTMLInputElement, value: string): boolean {
    // The page may have drawn its form again after the field before.
    if (!field.isConnected)
      return false
    field.value = value
    // Empty if this kind of field does not take it
    if (!field.value)
      return false
    field.dispatchEvent(new InputEvent('input', {
      bubbles: true,
      composed: true,
      inputType: 'insertText',
      data: value,
    }))
    field.dispatchEvent(new Event('change', { bubbles: true }))
    return true
  }

  let isUsed = false
  port.onMessage.addListener(({ until, origin, values }: Order) => {
    if (isUsed)
      return
    isUsed = true
    const isMeant = Date.now() <= until && location.origin === origin && globalThis.origin === origin
    port.postMessage(isMeant
      ? fill(values)
      : 0)
  })

  const { account, password, code, foreign } = look()
  port.postMessage({
    login: !!(account || password),
    password: !!password,
    code: code.length > 0,
    foreign,
  } satisfies Fields)
}

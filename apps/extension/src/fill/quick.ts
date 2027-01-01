// Isolated world. No account information, field values or secrets go through this button.
function quickKind(field: HTMLInputElement): 'password' | 'code' | null {
  if (field.readOnly || field.matches(':disabled') || !['text', 'number', 'tel', 'password'].includes(field.type))
    return null
  const tokens = field.autocomplete.split(' ')
  if (tokens.includes('one-time-code'))
    return 'code'
  if (field.type === 'password')
    return 'password'
  if (!['', 'on', 'off'].includes(field.autocomplete))
    return null
  const numeric = field.type !== 'text' || ['numeric', 'decimal'].includes(field.inputMode) || /\\d|0-9/.test(field.pattern)
  if (field.maxLength === 1 && field.type !== 'password') {
    const boxes = Array.from((field.form ?? document).querySelectorAll<HTMLInputElement>('input[maxlength="1"]')).filter(box => ['text', 'tel', 'number'].includes(box.type) && !box.readOnly && !box.matches(':disabled'))
    if (boxes.length >= 6 && boxes.length <= 8)
      return 'code'
  }
  if (!numeric)
    return null
  const words = [
    field.name,
    field.id,
    field.ariaLabel,
    ...Array.from(field.labels ?? [], label => label.textContent),
  ].join(' ')
  if (/zip|post|area|country|dial|promo|coupon|discount|voucher|gift|refer|invit|card|cvc|cvv|csc|sort|bank|tax|product|bar.?code|qr/i.test(words))
    return null
  return /code|otp|2fa|mfa|token|(?:two|2).?factor/i.test(words)
    ? 'code'
    : null
}

declare global {
  // eslint-disable-next-line vars-on-top
  var y3pQuickTarget: { token: string, field: WeakRef<HTMLInputElement> } | undefined
  // eslint-disable-next-line vars-on-top
  var stopY3pField: (() => void) | undefined
}

export function quickField(): void {
  if (globalThis.stopY3pField || window !== window.top || !isSecureContext)
    return
  const controller = new AbortController()
  const { signal } = controller
  const host = document.createElement('div')
  const root = host.attachShadow({ mode: 'closed' })
  const button = document.createElement('button')
  button.type = 'button'
  button.title = chrome.i18n.getMessage('fill')
  button.setAttribute('aria-label', button.title)
  button.style.cssText = 'display:grid;place-items:center;padding:0;border:none;border-radius:7px;background:#b9572f;cursor:pointer;width:24px;height:24px;box-shadow:0 0 0 1px #fff9,0 1px 4px #0003'
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg')
  svg.setAttribute('viewBox', '0 0 100 100')
  svg.setAttribute('width', '24')
  const path = document.createElementNS(svg.namespaceURI, 'path')
  path.setAttribute('d', 'M29 28 50 56M73 20 37 80')
  path.setAttribute('stroke', '#fff1e8')
  path.setAttribute('stroke-width', '14')
  path.setAttribute('stroke-linecap', 'round')
  svg.append(path)
  button.append(svg)
  root.append(button)

  let field: HTMLInputElement | null = null
  let suspended = false
  let frame = 0
  const size = new ResizeObserver(move)
  function hide() {
    size.disconnect()
    cancelAnimationFrame(frame)
    field = null
    host.remove()
  }
  function place() {
    if (!field?.isConnected || !field.checkVisibility({ opacityProperty: true, visibilityProperty: true }))
      return hide()
    const { left, right, top, bottom, height, width } = field.getBoundingClientRect()
    if (width < 24 || height < 16 || right <= 0 || bottom <= 0 || top >= innerHeight || left >= innerWidth)
      return host.remove()
    // Leave adjacent controls (including the next digit of a code) usable.
    const middle = Math.max(0, Math.min(innerHeight - 24, top + (height - 24) / 2))
    const free = (x: number, y: number) => {
      const at = document.elementFromPoint(x + 12, y + 12)
      return at === host || !at?.closest('input,button,select,textarea,a,[role=button]')
    }
    const positions: [number, number][] = [
      [right + 4, middle],
      [left - 28, middle],
      [right - 24, bottom + 4],
      [right - 24, top - 28],
    ]
    const [x, y] = positions.find(([x, y]) => x >= 0 && y >= 0 && x + 24 <= innerWidth && y + 24 <= innerHeight && free(x, y)) ?? [
      Math.max(0, right - 26),
      middle,
    ]
    host.style.cssText = `all:initial!important;position:fixed!important;z-index:2147483647!important;left:${x}px!important;top:${y}px!important;width:24px!important;height:24px!important`
    if (!host.isConnected)
      document.documentElement.append(host)
  }
  function move() {
    if (field) {
      cancelAnimationFrame(frame)
      frame = requestAnimationFrame(place)
    }
  }
  function focus(target: EventTarget | null) {
    if (suspended || target === host)
      return
    hide()
    if (target instanceof HTMLInputElement && quickKind(target)) {
      field = target
      size.observe(field)
      place()
    }
  }
  document.addEventListener('focusin', event => focus(event.composedPath()[0] ?? null), { signal, capture: true })
  document.addEventListener('focusout', () => queueMicrotask(() => {
    if (!root.activeElement && !field?.matches(':focus'))
      hide()
  }), { signal, capture: true })
  document.addEventListener('keydown', (event) => {
    if (event.key === 'Escape' && field) {
      if (root.activeElement)
        field.focus()
      hide()
    }
  }, { signal, capture: true })
  window.addEventListener('scroll', move, { capture: true, signal })
  window.addEventListener('resize', move, { signal })
  // Frozen documents can miss a change of settings. Manual activation lasts for one visit.
  window.addEventListener('pagehide', () => {
    suspended = true
    hide()
    globalThis.y3pQuickTarget = undefined
  }, { signal })
  window.addEventListener('pageshow', (event) => {
    if (!event.persisted || !suspended)
      return
    void chrome.runtime.sendMessage('resumeQuickField').then((enabled) => {
      if (signal.aborted || !enabled)
        return stop()
      suspended = false
      focus(document.activeElement)
    }).catch(stop)
  }, { signal })
  button.addEventListener('mousedown', event => event.preventDefault())
  button.addEventListener('click', (event) => {
    if (!event.isTrusted || !field?.isConnected || !document.hasFocus())
      return
    const kind = quickKind(field)
    if (!kind)
      return
    const token = crypto.randomUUID()
    globalThis.y3pQuickTarget = {
      token,
      field: new WeakRef(field),
    }
    const generateOnly = kind === 'password' && /(?:^|\s)new-password(?:\s|$)/i.test(field.getAttribute('autocomplete') ?? '')
    void chrome.runtime.sendMessage({ quickField: kind, token, generateOnly }).catch(hide)
  })
  function stop() {
    globalThis.stopY3pField = undefined
    globalThis.y3pQuickTarget = undefined
    controller.abort()
    hide()
    chrome.runtime.onMessage.removeListener(receive)
  }
  function receive(message: unknown) {
    if (message === 'stopQuickField')
      stop()
  }
  chrome.runtime.onMessage.addListener(receive)
  globalThis.stopY3pField = stop
  focus(document.activeElement)
}

import type { Ref } from 'vue'
import { onBeforeUnmount, onMounted } from 'vue'

/**
 * Moves the focus when the element that has it disappears, for example with a form or a row. It goes to the
 * row that stands there now, or else to `[data-focus]` or the heading in `<main>`, the search above the list, or the
 * left column. Whoever wants another place sets the focus in the same tick. What is given back does the same after a
 * page that stood in front of all this, without the search: the name of the vault says more there. Neither does the
 * search get it on a narrow page: that would bring up the keyboard of a phone.
 */
export function useKeptFocus(root: Readonly<Ref<HTMLElement | null>>, isNarrow: Readonly<Ref<boolean>>): { main: () => void } {
  let last: HTMLElement | null = null
  let list: Element | null = null
  let place = 0

  function remember({ target }: FocusEvent) {
    last = target as HTMLElement
    const row = last.closest('li')
    list = row?.parentElement ?? null
    place = row
      ? [...list!.children].indexOf(row)
      : 0
  }

  const find = (selector: string) => root.value?.querySelector<HTMLElement>(selector)
  const inMain = () => find('main [data-focus]') ?? find('main h2')
  // On a narrow page, the buttons of the vaults are hidden.
  const inNav = () => [
    ...root.value?.querySelectorAll<HTMLElement>('nav [aria-current=true]') ?? [],
  ].find(button => button.checkVisibility())
  const main = () => (inMain() ?? inNav())?.focus()

  function keep() {
    if (!last || last.isConnected || document.activeElement !== document.body)
      return
    last = null
    const row = list?.isConnected && list.children[Math.min(place, list.children.length - 1)]
    const button = row && row.querySelector<HTMLElement>('button')
    const next = button || (inMain() ?? (isNarrow.value
      ? null
      : find('[type=search]')) ?? inNav())
    next?.focus()
  }

  // Of the whole page, because a dialog can give the focus back to something that is gone.
  const observer = new MutationObserver(keep)
  onMounted(() => {
    root.value!.addEventListener('focusin', remember)
    observer.observe(document.body, { childList: true, subtree: true })
  })
  onBeforeUnmount(() => observer.disconnect())
  return { main }
}

/** Sets the focus, but not before every dialog is gone: they give it back to where it was. */
export function focusAfterDialogs(find: () => HTMLElement | null | undefined): void {
  if (document.querySelector('[role=dialog], [role=alertdialog]'))
    requestAnimationFrame(() => focusAfterDialogs(find))
  else
    setTimeout(() => find()?.focus())
}

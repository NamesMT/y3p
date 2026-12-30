import type { AxeResults, RunOptions } from 'axe-core'
import type { Page } from './index'
import { source } from 'axe-core'

type Axe = typeof globalThis & { axe: { run: (options: RunOptions) => Promise<AxeResults> } }

/**
 * What axe finds wrong in what a page shows now: the rules of WCAG 2.2 AA and its advice for good pages. In a line
 * each, with the rule and the element. Let animations end first: it measures the colours as they are. With `colours`,
 * only these: that is much faster.
 */
export async function axe(page: Page, { colours = false } = {}): Promise<string[]> {
  if (!await page.eval(() => 'axe' in globalThis))
    await page.send('Runtime.evaluate', { expression: `${source};0` })
  return await page.eval(async (colours) => {
    const { violations } = await (globalThis as Axe).axe.run({
      resultTypes: ['violations'],
      runOnly: colours
        ? ['color-contrast']
        : [
            'wcag2a',
            'wcag2aa',
            'wcag21a',
            'wcag21aa',
            'wcag22aa',
            'best-practice',
          ],
      // It would load the style sheets again, for a rule about turned screens.
      preload: false,
    })
    const isWrong = (id: string, selector: string) => {
      const element = document.querySelector(selector)!
      // An open list or menu holds the focus, and hides all else from a screen reader until it closes.
      if (['aria-hidden-focus', 'landmark-one-main', 'page-has-heading-one'].includes(id)) {
        const hidden = document.querySelector('[data-aria-hidden=true]')
        return !hidden || hidden.contains(document.activeElement) || !document.querySelector('[role=listbox], [role=menu]')
      }
      // An open menu belongs to its button, wherever it stands.
      if (id === 'region')
        return !element.closest('[data-reka-popper-content-wrapper]')
      // This rule also reads what no screen reader does, such as a code or the letter in an icon, and minds commas.
      if (id === 'label-content-name-mismatch') {
        const seen = element.cloneNode(true) as Element
        seen.querySelectorAll('[aria-hidden=true]').forEach(hidden => hidden.remove())
        const words = (text: string) => text.toLowerCase().split(/[\s,.·]+/).filter(Boolean).join(' ')
        return !words(element.ariaLabel ?? '').includes(words(seen.textContent))
      }
      return true
    }
    return violations.flatMap(({ id, nodes }) => nodes
      .filter(({ target }) => isWrong(id, String(target[0])))
      .map(({ html, any, all, none }) =>
        `${id}: ${html.slice(0, 160)} · ${[
          ...any,
          ...all,
          ...none,
        ].map(({ message }) => message).join(' ')}`))
  }, colours)
}

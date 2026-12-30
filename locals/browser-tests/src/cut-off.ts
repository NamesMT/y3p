import type { Page } from './index'

/** Texts that are cut off, or outside of the window where nobody can scroll to them. */
export function cutOff(page: Page): Promise<string[]> {
  return page.eval(() => {
    const found: string[] = []
    const texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT)
    while (texts.nextNode()) {
      const text = texts.currentNode
      const element = text.parentElement!
      if (!text.textContent!.trim() || element.closest('script') || !element.checkVisibility())
        continue
      const range = document.createRange()
      range.selectNodeContents(text)
      const { left, top, right, bottom } = range.getBoundingClientRect()
      let [minX, minY, maxX, maxY] = [0, 0, innerWidth, innerHeight]
      let isFixed = false
      // Only for a screen reader
      let isHidden = false
      let scrolls = false
      for (let parent: Element | null = element; parent && !isFixed; parent = parent.parentElement) {
        const { overflowX, overflowY, position } = getComputedStyle(parent)
        const box = parent.getBoundingClientRect()
        if (overflowX !== 'visible') {
          [minX, maxX] = [
            Math.max(minX, box.left),
            Math.min(maxX, box.right),
          ]
        }
        if (['auto', 'scroll'].includes(overflowY) && parent.scrollHeight > parent.clientHeight) {
          scrolls = true
        }
        else if (overflowY !== 'visible' && !scrolls) {
          [minY, maxY] = [
            Math.max(minY, box.top),
            Math.min(maxY, box.bottom),
          ]
        }
        isFixed = position === 'fixed'
        isHidden ||= position === 'absolute' && box.width <= 1
      }
      if (isHidden)
        continue
      // It can be scrolled into view, in its box or with the whole page.
      if (scrolls || (!isFixed && document.documentElement.scrollHeight > innerHeight))
        [minY, maxY] = [-Infinity, Infinity]
      if (left < minX - 1 || right > maxX + 1 || top < minY - 1 || bottom > maxY + 1)
        found.push(text.textContent!.trim())
    }
    // The fields, whose text is not in the page
    for (const field of document.querySelectorAll('input')) {
      if (field.clientHeight < Number.parseFloat(getComputedStyle(field).fontSize) * 1.2)
        found.push(field.id)
    }
    return found
  })
}

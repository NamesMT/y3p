/**
 * Each `await step?.('name')`, where a test can stop a module. Only calls with one plain text and with nothing that
 * hangs on them: no other code may go with them.
 */
export const STOPS = /(?:await\s+)?(?:[\w$#?]+\.)*\bstep\?\.\(\s*(['"`])((?:(?!\1|\$\{)[^\\\n])*)\1\s*\)(?!\s*(?:\?\.|[.([]))/g

/**
 * Takes the stops out of our modules, in every build but that of the tests. A call that this leaves is a mistake:
 * see `check-build.mjs` of the extension.
 * @type {import('vite').Plugin}
 */
export const withoutStops = {
  name: 'y3p:without-stops',
  enforce: 'pre',
  transform(code, id) {
    if (!id.includes('/node_modules/'))
      return code.replace(STOPS, 'undefined')
  },
}

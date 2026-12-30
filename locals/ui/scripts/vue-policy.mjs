const ASKS = 'typeof window !== "undefined" && window.trustedTypes'

/**
 * Vue asks for a Trusted Types policy when it loads. That of our pages refuses it, so that Chrome refuses `v-html`,
 * and then there is an error in the console and on the page of extensions. Vue works without one, so in a build it does
 * not ask.
 *
 * @returns {import('vite').Plugin} for every build whose pages have the policy of the extension
 */
export function withoutVuePolicy() {
  return {
    name: 'y3p:without-vue-policy',
    apply: 'build',
    transform(code, id) {
      if (!/\/@vue\/runtime-dom\/dist\/[^/]+\.js$/.test(id))
        return
      if (code.split(ASKS).length !== 2)
        throw new Error('Vue asks for its Trusted Types policy in another way now')
      return code.replace(ASKS, 'undefined')
    },
  }
}

// Says how much the popup loads before it can be used, and warns if that is a lot: `node check-size.mjs`.
// `test:build` runs it. The extension measures the whole of its own popup.
import path from 'node:path'
import process from 'node:process'
import { gzipSync } from 'node:zlib'
import { build } from 'vite'

/** In bytes, compressed: the scripts that these screens need at the start, without the logic of the extension. */
const LARGE = 88_000

const ENTRY = 'popup-size'
const root = path.resolve(import.meta.dirname, '..')

process.env.NODE_ENV = 'production'
const { output } = await build({
  configFile: path.join(root, 'vite.config.ts'),
  logLevel: 'warn',
  plugins: [
    {
      // The popup of `dev/daily.html`, started as the extension does it
      name: 'y3p:popup-size',
      // Instead of the pages in the configuration, not beside them
      configResolved({ build }) {
        build.rolldownOptions.input = ENTRY
      },
      resolveId: id => id === ENTRY
        ? `\0${ENTRY}`
        : null,
      load: id => id === `\0${ENTRY}`
        ? `import { createApp } from '${path.join(root, 'node_modules/vue')}'
import { applyTheme, builtInThemes } from '${path.join(root, 'src/index.ts')}'
import Daily from '${path.join(root, 'dev/Daily.vue')}'

applyTheme(document.documentElement, builtInThemes.calm, 'system')
createApp(Daily).mount('#app')`
        : null,
    },
  ],
  build: {
    write: false,
    // Not the invented data
    rolldownOptions: { external: /\/daily-data$/ },
  },
})

const chunks = new Map(output.filter(({ type }) => type === 'chunk').map(chunk => [chunk.fileName, chunk]))
/** The compressed size of these files and of all that they load at once. */
function size(names) {
  const all = new Set(names)
  let sum = 0
  // The set grows while it is read.
  for (const name of all) {
    const chunk = chunks.get(name)
    if (!chunk)
      continue
    sum += gzipSync(chunk.code).length
    for (const other of chunk.imports)
      all.add(other)
  }
  return sum
}

const start = size([
  ...chunks.values(),
].filter(({ isEntry }) => isEntry).map(({ fileName }) => fileName))
const kilobytes = bytes => `${(bytes / 1000).toFixed(1)} KB`
console.log(`Scripts of the popup, compressed: ${kilobytes(start)} at the start, ${kilobytes(size(chunks.keys()))} in all`)
if (start > LARGE)
  console.warn(`Warning: more than ${kilobytes(LARGE)} at the start. Check that the popup still opens fast.`)

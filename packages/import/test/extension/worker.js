// The test puts the built package here.
// eslint-disable-next-line antfu/no-import-dist
import { loadImport } from './dist/index.js'

// An error in here would never reach the page by itself.
globalThis.onmessage = async ({ data: { module, method, values } }) => {
  try {
    const importer = await loadImport(module)
    globalThis.postMessage({
      result: importer[method](...values),
    })
  }
  catch (error) {
    globalThis.postMessage({
      error: String(error),
    })
  }
}

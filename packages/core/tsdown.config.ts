import { defineConfig } from 'tsdown'

export default defineConfig({
  // The second one is not in `exports`. It keeps what needs no WebAssembly in a file of its own, so that a page that
  // uses only that does not get the rest.
  entry: ['src/index.ts', 'src/light.ts'],
  platform: 'neutral',
  dts: true,
  // Nothing from others: whoever ships this would not learn that it needs a notice.
  deps: { onlyBundle: [] },
})

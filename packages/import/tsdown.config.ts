import { defineConfig } from 'tsdown'

export default defineConfig({
  entry: 'src/index.ts',
  platform: 'neutral',
  dts: true,
  // Nothing from others: whoever ships this would not learn that it needs a notice.
  deps: { onlyBundle: [] },
})

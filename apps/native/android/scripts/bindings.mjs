import { execFileSync } from 'node:child_process'
import path from 'node:path'
import process from 'node:process'

const root = path.resolve(import.meta.dirname, '../../../..')
for (const [crate, binary] of [
  ['ffi', 'kotlin'],
  ['reader', 'reader'],
]) {
  execFileSync('cargo', [
    'run',
    '--quiet',
    '--locked',
    `--package=y3p-${crate}`,
    '--features=bindings',
    `--bin=${binary}-bindings`,
    '--',
    'generate',
    `src:y3p_${crate}`,
    '--language=kotlin',
    '--no-format',
    `--out-dir=${path.resolve(import.meta.dirname, '../app/src/main/kotlin')}`,
  ], {
    cwd: root,
    stdio: 'inherit',
    env: {
      ...process.env,
      CARGO_TARGET_DIR: path.join(root, 'target/bindings'),
    },
  })
}

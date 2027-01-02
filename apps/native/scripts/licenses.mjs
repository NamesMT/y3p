import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { licenses } from '../../../scripts/licenses.mjs'

const app = path.resolve(import.meta.dirname, '..')
const repo = path.resolve(app, '../..')
export const text = name => readFileSync(path.join(app, 'licenses', `${name}.txt`), 'utf8').trim()
const repoText = file => readFileSync(path.join(repo, file), 'utf8').trim()

const line = '='.repeat(80)
export const block = (names, notice) => `${line}\n${names.join('\n')}\n${line}\n\n${notice}\n`
const psl = repoText('locals/app/src/fill/public-suffixes.txt')
const [, pslVersion] = psl.match(/^\/\/ VERSION: (\S+)$/m)
const [, pslCommit] = psl.match(/^\/\/ COMMIT: (\S+)$/m)
const pslNotice = `Source: https://raw.githubusercontent.com/publicsuffix/list/${pslCommit}/public_suffix_list.dat
The newest one: https://publicsuffix.org/list/public_suffix_list.dat

Changed: the built list has the rules alone, without the comments, and with names in punycode. The rules
and their order are the same. It is under the same licence.

${repoText('apps/extension/licenses/mpl-2.0.txt')}`

export function writeLicenses(targets, hostNotices) {
  const crates = licenses(['y3p-ffi', 'y3p-reader'], targets, {
    'dart-sys': text('dart-sys'),
    'flutter_rust_bridge': text('flutter_rust_bridge'),
    'uniffi': text('uniffi'),
    'uniffi_core': text('uniffi'),
    'uniffi_pipeline': text('uniffi'),
  })
  const all = [
    crates,
    block(['Frequent passwords of SecLists, 2026-09-08 (MIT)'], repoText('locals/ui/src/first-run/common-passwords-LICENSE.txt')),
    block(
      ['EFF large word list, 2016-07-18 (CC-BY-3.0-US)'],
      `${repoText('locals/ui/src/generator/eff-large-wordlist-LICENSE.txt')}\n\n${repoText('apps/extension/licenses/cc-by-3.0-us.txt')}`,
    ),
    block([`Public Suffix List ${pslVersion} (MPL-2.0)`], pslNotice),
    ...hostNotices,
  ].join('\n')
  mkdirSync(path.join(app, 'assets'), { recursive: true })
  writeFileSync(path.join(app, 'assets/licenses.txt'), all)
}

import assert from 'node:assert/strict'
import { Buffer } from 'node:buffer'
import { spawnSync } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import fs from 'node:fs'
import { homedir } from 'node:os'
import path from 'node:path'
import process from 'node:process'
import { hasPath } from '../../../scripts/own-paths.mjs'
import { build, copyProject, differences, mistakes, popupSize, sizeWarning } from './check-build.mjs'

// Folders of one name, as `/src` in a container, or the home of root
for (const [text, isFound] of [
  ['a="/src/apps/start.ts"', true],
  ['file:///src/apps/start.ts', true],
  ['/src/apps/start.ts', true],
  ['core-1.0/src/lib.rs', false],
  ['/rustc/library/std/src/panicking.rs', false],
  ['a="/srcs/start.ts"', false],
])
  assert.equal(hasPath(Buffer.from(text), '/src'), isFound, text)
assert(hasPath(Buffer.from('panicked at/home/alex/start.ts'), '/home/alex'))
assert(!hasPath(Buffer.from('https://example.com'), '/'))

const copy = copyProject()
try {
  const app = path.join(copy, 'apps/extension')
  const dist = path.join(app, 'dist')

  function edit(file, change) {
    const place = path.join(app, file)
    fs.writeFileSync(place, change(fs.readFileSync(place, 'utf8')))
  }

  // The popup starts this worker. It has the core, and here tests can stop it.
  edit('../../locals/app/src/vault/worker.ts', text => `${text}
async function save(step?: (name: string) => Promise<void>) {
  await step?.('between both files')
  postMessage('saved')
}
addEventListener('messageerror', event => void save(event.data))
`)

  // And its page has the whole interface and the other worker, so that each part from others is there.
  edit('../../locals/app/src/page/Page.vue', text => text.replace('<script setup lang="ts">', `$&
import * as wholeUi from '@local/ui'
import { startWorker as startOther } from '../../../../apps/extension/src/workers'

startOther('import').postMessage(Object.keys(wholeUi))
console.log(wholeUi)
`))

  build(app, 'dist')
  assert.deepEqual(mistakes(app, dist), [])

  const script = 'chunks/popup.js'
  const assets = fs.readdirSync(path.join(dist, 'assets')).map(name => `assets/${name}`)
  assert(assets.some(name => name.endsWith('.wasm')))
  const worker = assets.find(name => name.endsWith('.js') && fs.readFileSync(path.join(dist, name), 'utf8').includes('messageerror'))
  assert(worker)

  const planted = path.join(app, 'planted')
  /** The mistakes of a build in which one file was changed or added. */
  function mistakesWith(file, change) {
    fs.rmSync(planted, { recursive: true, force: true })
    fs.cpSync(dist, planted, { recursive: true })
    const place = path.join(planted, file)
    fs.writeFileSync(place, change(fs.existsSync(place)
      ? fs.readFileSync(place, 'utf8')
      : ''))
    return mistakes(app, planted)
  }
  /** Finds exactly this mistake. */
  function refuses(file, change, message) {
    const found = mistakesWith(file, change)
    assert.equal(found.length, 1, `${message}: ${found.join('\n')}`)
    assert.match(found[0], message)
  }
  const line = code => text => `${text}\n${code}`
  const manifest = change => (text) => {
    const value = JSON.parse(text)
    change(value)
    return JSON.stringify(value)
  }

  refuses('manifest.json', manifest(it => it.permissions.push('tabs')), /^manifest\.json: "permissions" is .*"tabs"/)
  refuses('manifest.json', manifest(it => it.host_permissions = ['<all_urls>']), /^manifest\.json: "host_permissions"/)
  refuses('manifest.json', manifest(it => delete it.minimum_chrome_version), /^manifest\.json: "minimum_chrome_version"/)
  refuses('manifest.json', manifest(it => it.version = '9.9.9'), /^manifest\.json: "version"/)
  refuses('manifest.json', manifest((it) => {
    const policy = it.content_security_policy
    policy.extension_pages = policy.extension_pages.replace(`form-action 'none'; `, '')
  }), /^manifest\.json: "content_security_policy"/)

  for (const code of [
    `a="data:image/png;base64,AAAA"`,
    'a=`data:,x`',
    // eslint-disable-next-line no-template-curly-in-string
    'a=`data:${b};base64`',
    `a="data:"+b`,
  ])
    refuses(script, line(code), /^chunks\/popup\.js: a `data:` address/)
  refuses('assets/new.css', () => 'a{background:url(data:x)}', /^assets\/new\.css: a `data:` address/)

  for (const code of [
    `a="http://localhost:3000"`,
    `a="127.0.0.1:5173"`,
    `a="ws://example.com"`,
    `import"/@vite/client"`,
  ])
    refuses(script, line(code), /an address of a development server/)
  refuses(script, line(`a="y3p-development"`), /the patch for the development server/)
  refuses(script, line(`console.warn("[Vue warn]: x")`), /the development version of Vue/)
  refuses(script, line(`a="${path.join(app, 'src/start.ts')}"`), /a path of this computer/)
  refuses(script, line(`a="${path.join(homedir(), '.cargo/registry')}"`), /a path of this computer/)
  fs.rmSync(planted, { recursive: true, force: true })
  fs.cpSync(dist, planted, { recursive: true })
  fs.renameSync(path.join(planted, 'assets/import-worker.js'), path.join(planted, 'assets/import-worker-1.js'))
  assert(mistakes(app, planted).some(mistake => /^assets\/import-worker\.js is not there/.test(mistake)))
  refuses('test.html', () => '', /^test\.html: the page of the tests/)
  refuses(worker, line('e?.(`between both files`)'), /^assets\/worker-.*\.js: a stop for tests, "between both files"/)

  for (const file of [
    'passkey-page.js',
    'passkey-bridge.js',
    'quick-field.js',
    'save-login.js',
  ]) {
    refuses(file, line('import"./other.js"'), /: loads something else/)
    refuses(file, line(`a="${'x'.repeat(8000)}"`), /: larger than 8000 bytes/)
    fs.rmSync(path.join(planted, file))
    assert(mistakes(app, planted).some(mistake => mistake.startsWith(`${file} is not there`)))
  }
  refuses('passkey-page.js', line('chrome.runtime.id'), /^passkey-page\.js: something of the extension/)

  for (const part of [
    'y3p ',
    'argon2 ',
    'The Rust standard library ',
    'rxing ',
    'Manrope, ',
    'Public Suffix List ',
    '@vue/reactivity ',
    'reka-ui ',
    'shadcn-vue, ',
    'Lucide Icons and Contributors',
    'EFF large word list, ',
    'Frequent passwords of SecLists, ',
  ])
    refuses('licenses.txt', text => text.replaceAll(part, ''), new RegExp(`^licenses\\.txt: "${part}" is missing$`))

  const noise = `a="${randomBytes(120_000).toString('base64')}"`
  const size = popupSize(dist)
  assert(size.start > 50_000 && size.later > 50_000, JSON.stringify(size))
  // Too much is no mistake, only a warning.
  assert.deepEqual(mistakesWith(script, line(noise)), [])
  const larger = popupSize(planted)
  assert(larger.start > size.start + 100_000)
  assert.equal(larger.later, size.later)
  assert.match(sizeWarning(larger), new RegExp(`loads ${(larger.start / 1000).toFixed(1)} KB .* and ${(larger.later / 1000).toFixed(1)} KB more only when`))
  // The form is loaded only when somebody opens one, and what costs nothing at the start gives no warning.
  assert.deepEqual(mistakesWith('chunks/EntryEditor.js', line(noise)), [])
  const heavier = popupSize(planted)
  assert.equal(heavier.start, size.start)
  assert(heavier.later > size.later + 100_000)
  assert.equal(sizeWarning({ start: 1000, later: 1_000_000 }), null)
  // The popup does not load this one itself.
  assert.deepEqual(mistakesWith(worker, line(noise)), [])
  assert.deepEqual(popupSize(planted), size)
  // The core's rules for websites, and code that only looks like an address
  assert.deepEqual(mistakesWith(script, line('a={data:e,b:"localhost",c:"wss://x",d:{data:"x"}}')), [])

  const other = path.join(app, 'other')
  fs.cpSync(dist, other, { recursive: true })
  assert.deepEqual(differences(dist, other), [])
  fs.appendFileSync(path.join(other, 'popup.html'), ' ')
  fs.rmSync(path.join(other, 'vault.html'))
  fs.writeFileSync(path.join(other, 'new.js'), '')
  assert.deepEqual(differences(dist, other), ['new.js', 'popup.html', 'vault.html'])

  const run = () => spawnSync(process.execPath, [
    path.join(app, 'scripts/check-build.mjs'),
  ], { encoding: 'utf8' })
  const passed = run()
  assert.equal(passed.status, 0, passed.stderr)

  // The other builds, as they are really made
  build(app, 'dist-test')
  const ofTests = mistakes(app, path.join(app, 'dist-test')).join('\n')
  assert.match(ofTests, /^test\.html: the page of the tests/m)
  assert.match(ofTests, /a stop for tests, "between both files"/)

  // Stops that the build cannot take out. It must leave them and what follows them.
  const kept = [
    `await step?.('with more', file); postMessage(file, 'kept 1')`,
    `await step?.('a sum ' + file); postMessage(file, 'kept 2')`,
    // eslint-disable-next-line no-template-curly-in-string
    'await step?.(`half of ${file}`); postMessage(file, `kept 3`)',
    `await step?.('goes on').then(() => postMessage(file, 'kept 4'))`,
    `await step('always there'); postMessage(file, 'kept 5')`,
  ]
  edit('../../locals/app/src/vault/worker.ts', text => `${text}
async function saveAll(files: string[], step: (name: string, file?: string) => Promise<void>) {
  for (const file of files) {
    ${kept.join('\n    ')}
  }
}
addEventListener('message', event => void saveAll(event.data, event.data))
`)
  build(app, 'dist')
  const shipped = fs.readdirSync(path.join(dist, 'assets'))
    .filter(name => name.endsWith('.js'))
    .map(name => fs.readFileSync(path.join(dist, 'assets', name), 'utf8'))
    .join('')
  for (const [index, code] of kept.entries())
    assert(shipped.includes(`kept ${index + 1}`), code)
  assert(!shipped.includes('between both files'))
  const withStops = mistakes(app, dist)
  for (const code of kept) {
    const call = code.slice('await '.length, 'await '.length + 20)
    assert(withStops.some(it => it.startsWith('locals/app/src/vault/worker.ts: ') && it.includes(call)), `${code}\n${withStops.join('\n')}`)
  }

  build(app, 'dist', 'development')
  const refused = run()
  assert.equal(refused.status, 1)
  assert.match(refused.stderr, /the development version of Vue/)
}
finally {
  fs.rmSync(copy, { recursive: true, force: true })
}

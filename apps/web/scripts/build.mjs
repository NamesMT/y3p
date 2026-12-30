import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import fs from 'node:fs'
import { serve } from '../src/sw.js'
import { checkHeaders, headers, headersFor } from './headers.mjs'

const hash = bytes => createHash('sha256').update(bytes).digest('hex')

export function serviceWorker(files) {
  const policies = [
    headersFor('/'),
    headersFor('/reader/import.js'),
  ]
  const content = JSON.stringify([files, policies])
  const version = hash(serve.toString() + content)
  return `(${serve})('${version}', ...${content})\n`
}

export function finish() {
  const locales = '../../locals/locales/dist'
  const messages = {}
  const missed = {}
  for (const file of fs.readdirSync(locales).filter(file => file.endsWith('.json')).sort()) {
    const texts = JSON.parse(fs.readFileSync(`${locales}/${file}`, 'utf8'))
    const language = file.split(/[.-]/)[0]
    messages[language] = texts['web.missing']
    missed[language] = texts['sync.notSignedInTitle']
  }
  const callback = fs.readFileSync('public/signed-in.js', 'utf8').replace('signedIn({})', `signedIn(${JSON.stringify(missed)})`)
  fs.writeFileSync('dist/signed-in.js', callback)
  const check = `${fs.readFileSync('src/check.js', 'utf8').replace('export function', 'function')}\ncheckBrowser(${JSON.stringify(messages)})\n`
  const name = `assets/check-${hash(check).slice(0, 16)}.js`
  fs.writeFileSync(`dist/${name}`, check)
  const html = fs.readFileSync('dist/index.html', 'utf8').replace('<!-- check -->', `<script src="/${name}"></script>`)
  assert(html.includes(name))
  for (const [tag] of html.matchAll(/<(?:script|link|img)\b[^>]*>/gi))
    assert(/ (?:src|href)="\/(?!\/)/.test(tag), tag)
  fs.writeFileSync('dist/index.html', html)
  fs.writeFileSync('dist/_headers', headers)
  checkHeaders(fs.readFileSync('dist/_headers', 'utf8'))
  const files = {}
  for (const file of fs.globSync('**/*', { cwd: 'dist' }).sort()) {
    // Cloudflare sends `/signed-in.html` on to `/signed-in`, and a service worker may not keep that. It needs the network anyway.
    if (file === '_headers' || file.startsWith('signed-in.') || !fs.statSync(`dist/${file}`).isFile())
      continue
    files[file === 'index.html'
      ? '/'
      : `/${file.replaceAll('\\', '/')}`] = hash(fs.readFileSync(`dist/${file}`))
  }
  assert(Object.keys(files).some(path => path.startsWith('/reader/import-worker-')))
  fs.writeFileSync('dist/sw.js', serviceWorker(files))
}

import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'

// People choose their own HTTPS storage or run a server on this computer.
const page = 'default-src \'none\'; script-src \'self\' \'wasm-unsafe-eval\'; worker-src \'self\'; style-src \'self\'; img-src \'self\'; font-src \'self\'; manifest-src \'self\'; connect-src \'self\' https: http://localhost:* http://127.0.0.1:*; form-action \'none\'; base-uri \'none\'; frame-ancestors \'none\'; require-trusted-types-for \'script\'; trusted-types y3p-workers'
const reader = 'sandbox allow-scripts; default-src \'none\'; script-src \'wasm-unsafe-eval\''
const common = {
  'Referrer-Policy': 'no-referrer',
  'X-Content-Type-Options': 'nosniff',
  'Permissions-Policy': 'camera=(self), microphone=(), geolocation=()',
  'Strict-Transport-Security': 'max-age=31536000',
  'Cross-Origin-Opener-Policy': 'same-origin',
}
const policy = 'Content-Security-Policy'
const paths = [
  '/',
  '/index.html',
  '/assets/*',
  '/sw.js',
  '/reader/*',
  '/180.png',
  '/192.png',
  '/512.png',
  '/maskable.png',
  '/app.webmanifest',
  '/licenses.txt',
  '/public-suffixes.txt',
  '/signed-in',
  '/signed-in.html',
  '/signed-in.js',
]
export const headers = [
  '/*',
  ...Object.entries(common).map(([key, value]) => `  ${key}: ${value}`),
  ...paths.flatMap(path => [path, `  ${policy}: ${path === '/reader/*'
    ? reader
    : page}`]),
  '',
].join('\n')

export function headersFor(path) {
  if (!paths.some(rule => rule.endsWith('*')
    ? path.startsWith(rule.slice(0, -1))
    : path === rule)) {
    return common
  }
  return {
    ...common,
    [policy]: path.startsWith('/reader/')
      ? reader
      : page,
  }
}

export function checkHeaders(text) {
  // Pin the complete rules, including their scope and any additional directives.
  assert.equal(createHash('sha256').update(text).digest('hex'), '048b413426e14198f0647341768dd59dd009917d848dae46c4d01c3dd9166767')
}

import antfu from '@antfu/eslint-config'

// Our own rules for the apps and their interface. `scripts/verify-lint.mjs` has a file that breaks each of them.

const app = '{apps/extension,apps/web,locals/app}/src/**/*.{js,ts,vue}'
/** What every app shares. */
const shared = 'locals/app/src/**/*.{ts,vue}'
const ui = 'locals/ui/{src,dev}/**/*.{ts,vue}'
/** The only places in which web addresses are opened. `sign-in.ts` has the window of Google or Microsoft, `passkeys.ts` one of our own. */
const openers = ['apps/{extension,web}/src/open.ts', 'apps/web/src/sign-in.ts', 'apps/extension/src/background/passkeys.ts']
/** Runs in the world of web pages. */
const inPages = 'apps/extension/src/site-passkeys/page.ts'
/** The only places that send anything. Those of the web app load only its own files. */
const sender = 'locals/app/src/sync/http.ts'
const loaders = ['apps/web/src/sw.js', 'apps/web/src/workers.ts']

const messages = {
  platform: 'locals/app is for every app: what only Chrome or an extension has comes from its platform.ts.',
  border: 'locals/ui only draws: props in, events out. It gets nothing of Chrome, storage, WXT or the core, except for types.',
  reka: 'Only locals/ui/src/parts uses Reka UI.',
  inPages: 'This runs in web pages, beside their own scripts: it imports only types, and has nothing of the extension.',
  html: 'The policy of the pages refuses HTML from text.',
  webRtc: 'WebRTC gets past the policy of the pages, which keeps everything on this computer.',
  icon: 'Icon classes are `data:` addresses, which the policy refuses. Use a component.',
  open: 'Only src/open.ts of an app opens addresses.',
  send: 'Only locals/app/src/sync/http.ts sends requests: the policy of the pages allows every address.',
}

const outsideUi = '^(?:@y3p/|@wxt-dev/|wxt(?:/|$)|@local/(?:app|extension)(?:/|$))|/(?:apps/extension|app)/'
const outsideShared = '^(?:@wxt-dev/|wxt(?:/|$)|#imports$|@local/(?:extension|web)(?:/|$))|/apps/'
const reka = '^reka-ui(?:/|$)'

function importsNot(...patterns) {
  return {
    'ts/no-restricted-imports': [
      'error',
      { patterns },
    ],
  }
}
const notOutsideUi = { regex: outsideUi, message: messages.border, allowTypeImports: true }
const notOutsideShared = { regex: outsideShared, message: messages.platform }
const notReka = { regex: reka, message: messages.reka }

// The rule above does not see `import()`.
const importing = regex => `ImportExpression[source.value=/${regex.replaceAll('/', '\\/')}/]`

/** Selectors for scripts and templates alike. The first ones are those of the shared configuration. */
function syntaxNot(...selectors) {
  return {
    'no-restricted-syntax': [
      'error',
      'TSEnumDeclaration[const=true]',
      'TSExportAssignment',
      ...selectors,
    ],
    'vue/no-restricted-syntax': [
      'error',
      'DebuggerStatement',
      'LabeledStatement',
      'WithStatement',
      ...selectors,
    ],
  }
}
const everywhere = [
  { selector: ':matches(MemberExpression > .property, Property > .key)[name=/^(?:inner|outer)HTML$/]', message: messages.html },
  { selector: 'VDirectiveKey[argument.name=/^inner-?html$/]', message: messages.html },
  { selector: 'Identifier[name=/RTCPeerConnection$/]', message: messages.webRtc },
  { selector: 'VAttribute[directive=false][key.name=/class$/] > VLiteral[value=/(?:^|[\\s:(])i-/]', message: messages.icon },
  { selector: 'Literal[value=/(?:^|[\\s:(])i-[a-z]/]', message: messages.icon },
]
const sending = [
  // A file of the app itself is no request.
  { selector: 'CallExpression[callee.name="fetch"]:not([arguments.0.value="/public-suffixes.txt"])', message: messages.send },
  { selector: 'MemberExpression[object.name=/^(?:window|globalThis)$/][property.name="fetch"]', message: messages.send },
  { selector: 'MemberExpression[property.name=/^(?:sendBeacon|fetchLater)$/]', message: messages.send },
  { selector: 'NewExpression[callee.name=/^(?:XMLHttpRequest|WebSocket|WebSocketStream|EventSource|WebTransport)$/]', message: messages.send },
]
const opening = [
  { selector: 'MemberExpression[object.name=/^(?:window|globalThis)$/][property.name="open"]', message: messages.open },
  { selector: 'MemberExpression[property.name="create"]:matches([object.name=/^(?:tabs|windows)$/], [object.property.name=/^(?:tabs|windows)$/])', message: messages.open },
  { selector: 'VElement[name="a"] > VStartTag > :matches(VAttribute[key.name="href"], VAttribute[key.argument.name="href"])', message: messages.open },
]
const everyBrowser = [
  { selector: 'Identifier[name=/^(?:chrome|browser)$/]', message: messages.platform },
  {
    selector: importing(outsideShared),
    message: messages.platform,
  },
]
const notRekaLater = {
  selector: importing(reka),
  message: messages.reka,
}
const drawingOnly = [
  {
    selector: importing(outsideUi),
    message: messages.border,
  },
  { selector: 'Identifier[name=/^(?:chrome|localStorage|sessionStorage|indexedDB|caches)$/]', message: messages.border },
  { selector: 'MemberExpression[property.name="storage"]:matches([object.name="navigator"], [object.property.name="navigator"])', message: messages.border },
]

export default antfu(
  {
    typescript: true,
    vue: true,
    ignores: [
      'target',
      'vectors',
      // What a release wrote is never changed.
      'apps/extension/test/released',
      '**/pkg',
      // Flutter and Gradle write there.
      'apps/native/{build,.dart_tool}',
      'apps/native/android/{.gradle,.kotlin}',
    ],
  },
  {
    files: [app, ui],
    rules: {
      'vue/no-v-html': 'error',
      // `:style` does not write an attribute, so the policy allows it.
      'vue/no-static-inline-styles': [
        'error',
        { allowBinding: true },
      ],
      'no-restricted-globals': [
        'error',
        ...['global', 'self'].map(name => ({ name, message: 'Use `globalThis` instead.' })),
        { name: 'open', message: messages.open },
      ],
    },
  },
  {
    files: [app],
    rules: {
      ...importsNot(notReka),
      ...syntaxNot(...everywhere, ...opening, ...sending, notRekaLater),
    },
  },
  {
    files: [inPages],
    rules: {
      ...importsNot({ regex: '', message: messages.inPages, allowTypeImports: true }),
      ...syntaxNot(...everywhere, ...opening, ...sending, {
        selector: 'Identifier[name=/^(?:chrome|browser)$/]:not(MemberExpression > .property)',
        message: messages.inPages,
      }, {
        selector: 'ImportExpression',
        message: messages.inPages,
      }),
    },
  },
  {
    files: openers,
    rules: {
      ...syntaxNot(...everywhere, ...sending, notRekaLater),
      'no-restricted-globals': 'off',
    },
  },
  {
    files: [shared],
    rules: {
      ...importsNot(notOutsideShared, notReka),
      ...syntaxNot(...everywhere, ...opening, ...sending, ...everyBrowser, notRekaLater),
    },
  },
  {
    files: [sender],
    rules: syntaxNot(...everywhere, ...opening, ...everyBrowser, notRekaLater),
  },
  {
    files: loaders,
    rules: syntaxNot(...everywhere, ...opening, notRekaLater),
  },
  {
    files: [ui],
    rules: {
      ...importsNot(notOutsideUi, notReka),
      ...syntaxNot(...everywhere, ...opening, ...sending, ...drawingOnly, notRekaLater),
    },
  },
  {
    files: ['locals/ui/src/parts/**/*.{ts,vue}'],
    rules: {
      ...importsNot(notOutsideUi),
      ...syntaxNot(...everywhere, ...opening, ...sending, ...drawingOnly),
    },
  },
  {
    // What they start is in ordinary modules beside them.
    files: ['apps/extension/src/entrypoints/**/*.{ts,vue}'],
    rules: {
      'max-lines': [
        'error',
        { max: 10, skipBlankLines: true, skipComments: true },
      ],
    },
  },
)

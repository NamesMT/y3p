import type { Language } from '@local/locales/languages'
import type { DefaultTheme, HeadConfig, LocaleConfig } from 'vitepress'
import { createHash } from 'node:crypto'
import { existsSync, globSync, readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { languages } from '@local/locales/languages'
import { defineConfig } from 'vitepress'

const root = path.resolve(import.meta.dirname, '../../..')
const REPOSITORY = 'https://github.com/NamesMT/y3p'
const site = 'https://y3p.app'
/** The page of y3p on addons.mozilla.org. While it is empty, the guide says that the extension is not there yet. */
const FIREFOX_STORE = ''

type Texts = Record<`site.${string}`, string>

/** Those of the sheet `site.csv` in `locals/locales` */
function textsOf(code: string): Texts {
  return JSON.parse(readFileSync(path.join(root, `locals/locales/dist/site/${code}.json`), 'utf8'))
}

function appTexts(code: string): Record<string, string> {
  return JSON.parse(readFileSync(path.join(root, `locals/locales/dist/${code}.json`), 'utf8'))
}

/** Words of the app that the scenes of `EveryDay.vue` show, so that they are the same */
function demoTexts(code: string): Record<`demo.${string}`, string> {
  const texts = appTexts(code)
  // Has both kinds in one text
  const kits = [
    ...texts['kit.kind']!.matchAll(/(strict|other) \{([^}]*)\}/g),
  ].map(([, kind, text]) => [`demo.${kind === 'strict'
    ? 'strictKit'
    : 'normalKit'}`, text!])
  return Object.fromEntries([
    ...kits,
    ...Object.entries({
      vault: 'start.personal',
      copied: 'syncSetup.copied',
      account: 'field.account',
      password: 'field.password',
      signIn: 'sync.signIn',
      unlock: 'lock.passkey',
      withPasskey: 'sitePasskeys.signInTitle',
      save: 'common.save',
      synced: 'sync.synced',
      imported: 'import.complete',
      offline: 'sync.offline',
      passwords: 'start.passwords',
      use: 'generator.use',
      generate: 'generator.title',
      kit: 'common.recoveryKit',
      masterPassword: 'common.masterPassword',
      allowAndFill: 'popup.allowAndFill',
    }).map(([name, key]) => [`demo.${name}`, texts[key]!]),
  ])
}

/** English is at the top, and each other language in a folder with its code. */
const codes = Object.keys(languages).filter(code => code === 'en' || existsSync(path.join(import.meta.dirname, '..', code))) as Language[]

function codeOf(page: string): Language {
  const [folder] = page.split('/')
  return codes.find(code => code === folder) ?? 'en'
}

function localeOf(code: Language): LocaleConfig<DefaultTheme.Config>[string] {
  const texts = textsOf(code)
  const t = (key: string) => texts[`site.${key}`]!
  const at = code === 'en'
    ? '/'
    : `/${code}/`
  /** These quote files of the repository, which are in English. */
  const english = (key: string) => code === 'en'
    ? t(key)
    : `${t(key)} (English)`
  return {
    label: languages[code],
    lang: code,
    link: at,
    description: t('description'),
    themeConfig: {
      nav: [
        {
          text: t('guide'),
          link: `${at}guide/start`,
          activeMatch: `^${at}guide/`,
        },
        {
          text: t('tests'),
          link: `${at}tests/`,
          activeMatch: `^${at}tests/`,
        },
        {
          text: t('security'),
          link: `${at}security`,
        },
        {
          text: t('ownServer'),
          link: `${at}server`,
        },
      ],
      sidebar: [
        {
          text: t('guide'),
          items: [
            {
              text: t('start'),
              link: `${at}guide/start`,
            },
            {
              text: t('webApp'),
              link: `${at}guide/web`,
            },
            {
              text: t('firefox'),
              link: `${at}guide/firefox`,
            },
            {
              text: t('backup'),
              link: `${at}guide/backup`,
            },
          ],
        },
        {
          text: t('daily'),
          items: [
            {
              text: t('sync'),
              link: `${at}guide/sync`,
            },
            {
              text: t('import'),
              link: `${at}guide/import`,
            },
            {
              text: t('filling'),
              link: `${at}guide/fill`,
            },
            {
              text: t('passkeys'),
              link: `${at}guide/passkeys`,
            },
            {
              text: appTexts(code)['locked.name']!,
              link: `${at}guide/extra-lock`,
            },
          ],
        },
        {
          text: t('tests'),
          items: [
            {
              text: t('testsAll'),
              link: `${at}tests/`,
            },
            {
              text: t('testsCode'),
              link: `${at}tests/code`,
            },
            {
              text: t('testsPassword'),
              link: `${at}tests/password`,
            },
            {
              text: t('testsPasskey'),
              link: `${at}tests/passkey`,
            },
            {
              text: t('testsOther'),
              link: `${at}tests/other-site`,
            },
          ],
        },
        {
          text: t('trust'),
          items: [
            {
              text: t('protects'),
              link: `${at}security`,
            },
            {
              text: t('limits'),
              link: `${at}guide/limits`,
            },
            {
              text: english('privacy'),
              link: `${at}privacy`,
            },
          ],
        },
        {
          text: t('host'),
          items: [
            {
              text: english('ownServer'),
              link: `${at}server`,
            },
          ],
        },
      ],
      outline: {
        level: [2, 3],
        label: t('outline'),
      },
      docFooter: {
        prev: t('previous'),
        next: t('next'),
      },
      sidebarMenuLabel: t('menu'),
      returnToTopLabel: t('top'),
      darkModeSwitchLabel: t('dark'),
      darkModeSwitchTitle: t('toDark'),
      lightModeSwitchTitle: t('toLight'),
      langMenuLabel: t('languages'),
      footer: {
        message: t('footer'),
      },
      notFound: {
        title: t('notFound'),
        quote: t('notFoundAbout'),
        linkText: t('home'),
        linkLabel: t('home'),
      },
    },
  }
}

function addressesOf(page: string): HeadConfig[] {
  if (page === '404.md')
    return []
  const code = codeOf(page)
  const name = code === 'en'
    ? page
    : page.slice(code.length + 1)
  const inLanguage = (code: Language) => `${site}/${code === 'en'
    ? ''
    : `${code}/`}${name.replace(/(?:index)?\.md$/, '')}`
  // The same English text at several addresses
  const isEnglish = ['privacy.md', 'server.md'].includes(name)
  const own = inLanguage(isEnglish
    ? 'en'
    : code)
  return [
    [
      'link',
      { rel: 'canonical', href: own },
    ],
    [
      'meta',
      { property: 'og:url', content: own },
    ],
    ...(isEnglish
      ? []
      : codes.map((code): HeadConfig => [
          'link',
          {
            rel: 'alternate',
            hreflang: code,
            href: inLanguage(code),
          },
        ])),
  ]
}

function searchOf(code: Language): DefaultTheme.LocalSearchOptions['translations'] {
  const texts = textsOf(code)
  const t = (key: string) => texts[`site.${key}`]!
  return {
    button: {
      buttonText: t('search'),
      buttonAriaLabel: t('search'),
    },
    modal: {
      displayDetails: t('details'),
      resetButtonTitle: t('reset'),
      backButtonTitle: t('back'),
      noResultsText: t('noResults'),
      footer: {
        selectText: t('select'),
        navigateText: t('navigate'),
        closeText: t('close'),
      },
    },
  }
}

export default defineConfig({
  title: 'y3p',
  outDir: 'dist',
  cleanUrls: true,
  metaChunk: true,
  srcExclude: ['README.md'],
  sitemap: { hostname: site },
  head: [
    [
      'link',
      { rel: 'icon', href: '/icon.svg', type: 'image/svg+xml' },
    ],
    [
      'link',
      {
        rel: 'icon',
        href: '/icon-32.png',
        type: 'image/png',
        sizes: '32x32',
      },
    ],
    [
      'meta',
      { property: 'og:image', content: `${site}/card.png` },
    ],
    [
      'meta',
      { property: 'og:type', content: 'website' },
    ],
    [
      'meta',
      { property: 'og:site_name', content: 'y3p' },
    ],
    [
      'meta',
      { property: 'og:image:alt', content: 'y3p: yep, another authenticator. 2FA codes, passwords and tokens' },
    ],
    [
      'meta',
      { name: 'twitter:card', content: 'summary_large_image' },
    ],
  ],
  transformHead: ({ title, description, assets, page }) => [
    ...addressesOf(page),
    // Else the first text is wider than in our font, and what is below it moves.
    ...assets.filter(file => /\/ibm-plex-sans-latin\.[^/]*\.woff2$/.test(file)).map((href): HeadConfig => [
      'link',
      {
        rel: 'preload',
        href,
        as: 'font',
        type: 'font/woff2',
        crossorigin: '',
      },
    ]),
    [
      'meta',
      { property: 'og:title', content: title },
    ],
    [
      'meta',
      { property: 'og:description', content: description },
    ],
  ],
  markdown: {
    config(md) {
      // The pages also link to files of the repository, which the site does not have.
      md.core.ruler.push('repository-links', (state) => {
        const page = (state.env as { path?: string }).path
        if (!page)
          return
        for (const link of state.tokens.flatMap(({ children }) => children ?? [])) {
          const href = link.attrGet('href')
          if (link.type !== 'link_open' || !href?.startsWith('.'))
            continue
          const file = path.relative(root, path.resolve(path.dirname(page), href))
          if (!file.startsWith(`apps${path.sep}website`))
            link.attrSet('href', `${REPOSITORY}/blob/main/${file.replaceAll(path.sep, '/')}`)
        }
      })
    },
  },
  locales: Object.fromEntries(codes.map(code => [
    code === 'en'
      ? 'root'
      : code,
    localeOf(code),
  ])),
  transformPageData(page) {
    const code = codeOf(page.relativePath)
    page.frontmatter.firefoxStore = FIREFOX_STORE || undefined
    if (page.frontmatter.layout === 'page') {
      page.frontmatter.texts = {
        ...textsOf(code),
        ...demoTexts(code),
      }
    }
    if (page.relativePath.includes('tests/')) {
      const app = appTexts(code)
      page.frontmatter.texts = {
        ...Object.fromEntries(Object.entries(textsOf(code)).filter(([key]) => key.startsWith('site.test'))),
        // Fields of the app that somebody types into
        'site.appName': app['field.name'],
        'site.appAccount': app['field.account'],
        'site.appWebsite': app['form.website'],
        'site.appKey': app['field.otp'],
      }
    }
  },
  themeConfig: {
    logo: { src: '/icon.svg', alt: '' },
    socialLinks: [
      { icon: 'github', link: REPOSITORY },
    ],
    search: {
      provider: 'local',
      options: {
        locales: Object.fromEntries(codes.map(code => [
          code === 'en'
            ? 'root'
            : code,
          {
            translations: searchOf(code),
          },
        ])),
      },
    },
  },
  vite: {
    resolve: {
      alias: [
        {
          find: /^.*\/VPNavBarTranslations\.vue$/,
          replacement: path.join(import.meta.dirname, 'theme/LanguageMenu.vue'),
        },
      ],
    },
  },
  // Cloudflare sends these headers. Only the scripts that are in the pages now may run.
  buildEnd({ outDir }) {
    const hashes = new Set<string>()
    for (const file of globSync('**/*.html', { cwd: outDir })) {
      for (const [, attributes, script] of readFileSync(path.join(outDir, file), 'utf8').matchAll(/<script([^>]*)>([\s\S]*?)<\/script>/g)) {
        if (script && !attributes!.includes('src='))
          hashes.add(`'sha256-${createHash('sha256').update(script).digest('base64')}'`)
      }
    }
    const policy = [
      'default-src \'none\'',
      `script-src 'self' ${[...hashes].sort().join(' ')}`,
      'style-src \'self\' \'unsafe-inline\'',
      'img-src \'self\' data:',
      'font-src \'self\'',
      'connect-src \'self\'',
      'base-uri \'none\'',
      'form-action \'none\'',
      'frame-ancestors \'none\'',
    ].join('; ')
    writeFileSync(path.join(outDir, '_headers'), `/*
  Content-Security-Policy: ${policy}
  Referrer-Policy: no-referrer
  X-Content-Type-Options: nosniff
  Permissions-Policy: camera=(), microphone=(), geolocation=()
  Cross-Origin-Opener-Policy: same-origin

/assets/*
  Cache-Control: public, max-age=31536000, immutable
`)
  },
})

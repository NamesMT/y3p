import { afterEach, beforeEach, expect, it } from 'vitest'
import { language, languageFor, locale, piecesOf, t, useBrowser, useLanguage } from './index'

beforeEach(() => useLanguage('en'))
afterEach(() => useLanguage('en'))

it('puts values, numbers and forms into a text', () => {
  expect(t('trash.title')).toBe('Trash')
  expect(t('entry.copyFor', { kind: 'token', name: 'Shop' })).toBe('Copy token for Shop')
  expect(t('trash.reminder', { number: 1 })).toBe('1 entry has been in the trash for 30 days.')
  expect(t('trash.reminder', { number: 1200 })).toBe('1,200 entries have been in the trash for 30 days.')
  // Not read as a part of the text
  expect(t('trash.restoreOne', { name: '<b>{number}' })).toBe('Restore <b>{number}')
  expect(piecesOf('trash.title')).toEqual(['Trash'])
})

it('names the browser', () => {
  expect(t('look.system')).toBe('Same as Chrome')
  useBrowser('Firefox')
  expect(t('look.system')).toBe('Same as Firefox')
  const address = 'chrome://extensions/shortcuts'
  expect(t('settings.shortcutNone', { address })).toContain('open about:addons, click the gear')
  useBrowser('Chrome')
  expect(t('settings.shortcutNone', { address })).toBe(`No keys are set for this. You can choose some at ${address}.`)
})

it('takes the last language that was asked for', async () => {
  await Promise.all([
    useLanguage('ru'),
    useLanguage('vi'),
  ])
  expect(language()).toBe('vi')
  expect(locale()).toBe('vi')
  await useLanguage('en')
  expect(locale()).toBe('en-GB')
})

it.each([
  [
    ['fr-CA', 'en'],
    'fr',
  ],
  [
    ['nl', 'de-AT'],
    'de',
  ],
  [
    ['pt-PT'],
    'pt-BR',
  ],
  [
    ['zh'],
    'zh-CN',
  ],
  [
    ['zh-SG'],
    'zh-CN',
  ],
  [
    ['zh-TW', 'ja'],
    'ja',
  ],
  [
    ['zh-Hant-HK'],
    'en',
  ],
  [
    ['not a language!', 'ko-KR'],
    'ko',
  ],
  [[], 'en'],
] as const)('for %j it is %s', (wanted, found) => expect(languageFor(wanted)).toBe(found))

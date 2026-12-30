import { language, locale } from '@local/locales'

// The words around numbers and dates, for all screens.

const DAY = 24 * 60 * 60 * 1000

/** Whole sentences in one line. */
export function sentences(...all: (string | false | null | undefined)[]): string {
  return all.filter(Boolean).join(['ja', 'zh-CN'].includes(language())
    ? ''
    : ' ')
}

/** The date here, such as "26 November". With the year if it is not this one. */
export function dateText(ms: number, now = Date.now()): string {
  const date = new Date(ms)
  const text = date.toLocaleDateString(locale(), {
    day: 'numeric',
    month: 'long',
    year: date.getFullYear() === new Date(now).getFullYear()
      ? undefined
      : 'numeric',
  })
  // The day and the month stay together.
  return language() === 'en'
    ? text.replace(' ', '\u00A0')
    : text
}

/** "25 December, 14:05": there can be several on one day. */
export function momentText(ms: number, now = Date.now(), withSeconds = false): string {
  const time = new Date(ms).toLocaleTimeString(locale(), {
    hour: '2-digit',
    minute: '2-digit',
    second: withSeconds
      ? '2-digit'
      : undefined,
  })
  return `${dateText(ms, now)}, ${time}`
}

/** 31 December 9999. The format allows later days, but a date field does not. */
const LAST_DAY = 2_932_896

/** Midnight in UTC of a day that is counted since 1970 */
export const dateOfDay = (days: number) => new Date(Math.min(days, LAST_DAY) * DAY)

/** The same in every time zone */
export function dayText(days: number): string {
  return dateOfDay(days).toLocaleDateString(locale(), {
    day: 'numeric',
    month: 'long',
    year: 'numeric',
    timeZone: 'UTC',
  })
}

/** "1,200" */
export const numberIn = (number: number): string => number.toLocaleString(locale())

/** "a, b and c" */
export const listText = (items: Iterable<string>): string => new Intl.ListFormat(locale()).format(items)

/** The same in pieces, for items that are drawn in a way of their own. */
export const listParts = (items: Iterable<string>) => new Intl.ListFormat(locale()).formatToParts(items)

/** A foreign text inside of ours. Without the marks, one that is written from right to left could turn ours around. */
export const isolated = (text: string) => `\u2068${text}\u2069`

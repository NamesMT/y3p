import { language } from '@local/locales'

// The only file that opens an address: a page can send data out in one.

/** The notices of everything in the app, which the build writes. */
export function openLicenses(): void {
  window.open('/licenses.txt', '_blank', 'noopener')
}

/** Only what the user clicked: the address is in one of their entries. */
export function openWebsite(address: string): void {
  if (/^https?:\/\//.test(address))
    window.open(address, '_blank', 'noopener,noreferrer')
}

/** The website about y3p, in the language of the app */
export function openHome(): void {
  const code = language()
  window.open(`https://y3p.app/${code === 'en'
    ? ''
    : `${code}/`}`, '_blank', 'noopener,noreferrer')
}

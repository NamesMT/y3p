import type { PasskeyWebsite } from '@local/ui'
import { publicSuffixes } from '../fill/match'

/** The part of a host that somebody has registered. Empty if there is none, as in `localhost`. */
export function registered(host: string, isPublicSuffix: (host: string) => boolean): string {
  const labels = host.split('.')
  for (let i = labels.length - 1; i >= 0; i--) {
    const name = labels.slice(i).join('.')
    if (!isPublicSuffix(name))
      return name
  }
  return ''
}

/** For the screens, which emphasize that part. The origin has to come from the browser. */
export async function websiteOf(origin: string, relatedRpId?: string): Promise<PasskeyWebsite> {
  return {
    host: origin,
    ...(relatedRpId && { relatedRpId }),
    domain: registered(new URL(origin).hostname, await publicSuffixes()),
  }
}

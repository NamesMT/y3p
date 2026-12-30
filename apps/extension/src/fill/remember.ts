import type { EntryView } from '@local/ui'
import { matching } from '@local/app/fill/match'
import { websiteAddress } from '@y3p/core'

/**
 * The address for `RememberSite`, after the code of an entry was copied, or `null` if there is nothing to ask.
 * After a yes, `addWebsite` saves it. `url` is that of the tab, if Chrome gives it. `isWanted` is the setting
 * "Offer to remember websites".
 */
export async function siteToRemember(entry: EntryView, url: string | undefined, isWanted: boolean): Promise<string | null> {
  const address = url && websiteAddress(url)
  if (!isWanted || !address || entry.kind !== 'code' || !entry.canEdit)
    return null
  return (await matching([entry], address)).length
    ? null
    : address
}

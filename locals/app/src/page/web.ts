import type { Installation, VaultView } from '@local/ui'
import type { Ref } from 'vue'
import type { Vaults } from '../vault/client'
import { watch } from 'vue'

/** What only the web app gives to the page: a browser can delete everything that a website keeps. */
export interface WebNotices {
  installation: Ref<Installation>
  /** Only while `installation` is `prompt`, straight from the click */
  install: () => void
  /** The website about y3p */
  openHome: () => void
  /** A new version is ready. */
  waiting: Ref<boolean>
  /** `done` reloads the page. `refused`: another tab could not save or did not answer. */
  update: () => Promise<'done' | 'refused'>
  /** Asks the browser to keep what is stored. Whether it said yes. */
  persist: () => Promise<boolean>
}

/**
 * What is missing to get an open vault back after the browser has deleted it: `null` if there is a backup that was
 * checked, if the saved kit opens the synced copy, or if another device has the vault too. What such a backup lacks is
 * said by the line about it.
 */
export function missingCopy({ backup, sync }: VaultView): 'copy' | 'kit' | null {
  if (backup.state !== 'none' && backup.state !== 'unknown')
    return null
  if (!sync || sync.at === null)
    return 'copy'
  if (sync.isElsewhere)
    return null
  // Nobody joins a vault with its password alone.
  return backup.state === 'none' && !backup.kitSaved
    ? 'kit'
    : 'copy'
}

/** Asks for each vault that is made, restored or joined. */
export function keepNewVaults({ isReady, views }: Pick<Vaults, 'isReady' | 'views'>, persist: WebNotices['persist']): void {
  watch(() => isReady.value
    ? views.value.filter(({ removed }) => !removed).length
    : null, (now, before) => {
    // Those that were here before are no reason to ask again.
    if (now !== null && before !== null && now > before)
      void persist()
  })
}

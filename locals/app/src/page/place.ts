/** Where the full page is, as it stands after `#`: numbers and ids only. Anybody can write such an address. */
export interface Place {
  vault: number
  entry: string | null
}

/** `null` for anything else than a place. */
export function readPlace(hash: string): Place | null {
  const [, vault, entry = null] = /^#(\d{1,9})(?:\/([0-9a-f]{32}))?$/.exec(hash) ?? []
  return vault
    ? {
        vault: Number(vault),
        entry,
      }
    : null
}

export function writePlace({ vault, entry }: Place): string {
  return entry
    ? `#${vault}/${entry}`
    : `#${vault}`
}

export interface Wish {
  what: 'recover' | 'backup' | 'sync' | 'camera'
  vault: number
}

/**
 * The popup leads there with `recover=<number>`, `backup=<number>`, `sync=<number>` or `camera=<number>`. That
 * only opens the page on which a code is typed or scanned, or the one with the state of the backup or of sync. The user
 * turns the camera on.
 */
export function readWish(hash: string): Wish | null {
  const [, what, vault] = /^#(recover|backup|sync|camera)=(\d{1,9})$/.exec(hash) ?? []
  return what
    ? {
        what: what as Wish['what'],
        vault: Number(vault),
      }
    : null
}

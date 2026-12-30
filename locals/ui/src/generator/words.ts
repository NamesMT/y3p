import list from './eff-large-wordlist.txt?raw'

/** The large word list of the EFF. Its licence is beside it. */
export const words: readonly string[] = list.trim().split('\n')

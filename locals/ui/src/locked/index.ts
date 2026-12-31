import { defineAsyncComponent } from 'vue'

export { default as LockMark } from './LockMark.vue'
export { addedText, isSealed, removedText, unreadableText } from './texts'

/** Loaded when they are shown: the popup needs none of them at the start. */
export const AskForEntry = defineAsyncComponent(() => import('./AskForEntry.vue'))
export const LockEntry = defineAsyncComponent(() => import('./LockEntry.vue'))
export const RemoveLock = defineAsyncComponent(() => import('./RemoveLock.vue'))

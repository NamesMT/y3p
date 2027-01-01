import { reactive } from 'vue'

/** In milliseconds, as the user chose them under Advanced. The app sets them before it draws a page. */
export const waits = reactive({
  /** Until the buttons of a question from a website work: see `site-passkeys/safe.ts` */
  buttons: 500,
  /** How long a secret stays on the screen */
  shown: 30_000,
  /** Until a passkey alone no longer unlocks: see `isPasswordDue`. `Infinity` for never */
  password: 7 * 24 * 3_600_000,
})

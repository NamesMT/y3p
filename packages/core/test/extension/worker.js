/* global chrome */
import { useVault } from './vault.js'

// Loads the core inside of the handler, as every service worker has to.
chrome.runtime.onMessage.addListener((_message, _sender, respond) => {
  useVault().then(respond, error => respond(String(error)))
  return true
})

/* global chrome */
// The test puts the built package here.
// eslint-disable-next-line antfu/no-import-dist
import { websiteAddress } from './dist/index.js'
import { useVault } from './vault.js'

// The test calls these.
globalThis.inPage = useVault
globalThis.websiteAddress = websiteAddress
globalThis.inWorker = () => chrome.runtime.sendMessage('use a vault')

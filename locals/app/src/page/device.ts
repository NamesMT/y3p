import { t } from '@local/locales'

/** What a new device is called at first. The user can change it. */
export function deviceName(): string {
  // Only Chrome and its relatives say it.
  const { platform = systemIn(navigator.userAgent) } = (navigator as { userAgentData?: { platform: string } }).userAgentData ?? {}
  return platform === undefined
    ? t('start.deviceUnknown')
    : t('start.device', { system: platform })
}

function systemIn(agent: string): string | undefined {
  const found = /iPhone|iPad|Android|Windows|Macintosh|Linux/.exec(agent)?.[0]
  return found === 'Macintosh'
    ? 'macOS'
    : found
}

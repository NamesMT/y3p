import type { StorageType, SyncFailure, SyncNote, SyncPause, SyncView } from '../model'
import type { Cloud } from './clouds'
import { t } from '@local/locales'
import { dateText, listText, momentText } from '../lib/texts'
import { cloudOf } from './clouds'

const MINUTE = 60_000

/** How long ago, for the texts that say it. After a day only the date. */
export function ago(at: number, now: number): { unit: 'now' | 'minutes' | 'hours' | 'date', number: number, date: string } {
  const minutes = Math.floor((now - at) / MINUTE)
  const hours = Math.floor(minutes / 60)
  const date = dateText(at, now)
  // Also a time from later: the clock was set back.
  if (minutes < 1)
    return { unit: 'now', number: 0, date }
  if (minutes < 60)
    return { unit: 'minutes', number: minutes, date }
  return hours < 24
    ? { unit: 'hours', number: hours, date }
    : { unit: 'date', number: 0, date }
}

export interface SyncLineText {
  text: string
  /** The user has to do something: the line leads there. */
  asks: boolean
}

/** "28 December, 11:55 (5 minutes ago)". After a day only the date. */
export function lastSyncText(at: number | null, now: number): string {
  if (at === null)
    return t('sync.never')
  const moment = momentText(at, now)
  const { unit, number } = ago(at, now)
  return unit === 'date'
    ? moment
    : t('sync.lastAgo', { unit, number, moment })
}

/** What the user calls the place of a vault. */
export function whereText({ type, address, account }: { type: StorageType, address: string, account?: string | null }): string {
  const cloud = cloudOf(type)
  if (!cloud)
    return address
  return account
    ? `${cloud.name} (${account})`
    : cloud.name
}

/** What helps while the storage can't be used, and when y3p tries again. */
export function offlineText({ why, next }: Extract<SyncView['state'], { type: 'offline' }>, type: SyncView['type'], now: number): string {
  const help = {
    device: () => t('sync.noNetwork'),
    unreachable: () => t('sync.checkServer', { storage: type }),
    slow: () => t('sync.maybeSlow'),
    busy: () => t('sync.cantAnswer'),
  }[why]()
  const left = next - now
  const again = left <= 0
    ? t('sync.againNow')
    : left < MINUTE
      ? t('sync.againSoon')
      : t('sync.againIn', {
          number: Math.round(left / MINUTE),
        })
  return t('sync.offlineText', { help, again })
}

/** The one line about sync, the same everywhere. */
export function syncText({ state, at, type, newPassword, newKit, notes }: SyncView, now: number): SyncLineText {
  // First: after the vault locks, only the new ones open it.
  if (newPassword || newKit) {
    return {
      text: newPassword
        ? t('sync.confirmPassword')
        : t('sync.confirmKit'),
      asks: true,
    }
  }
  switch (state.type) {
    case 'synced':
      if (notes.length) {
        return {
          text: t('sync.lookAtNotes'),
          asks: true,
        }
      }
      return {
        text: at === null
          ? t('sync.synced')
          : t('sync.syncedAgo', ago(at, now)),
        asks: false,
      }
    case 'partly':
      return {
        text: t('sync.partly'),
        asks: true,
      }
    case 'waiting':
      return {
        text: t('sync.waiting'),
        asks: false,
      }
    case 'uploading':
      return {
        text: t('sync.uploading'),
        asks: false,
      }
    case 'offline':
      if (state.why === 'device') {
        return {
          text: t('sync.offline'),
          asks: false,
        }
      }
      return {
        text: t(`sync.${state.why}`, {
          storage: type,
          cloud: cloudOf(type)?.name ?? '',
        }),
        asks: false,
      }
    case 'paused':
      return {
        text: t('sync.paused'),
        asks: true,
      }
  }
}

/** What sync found out. `names`: of what is in `ids`. */
export function noteText({ type, ids }: SyncNote, names: Record<string, string>): { title: string, text: string } {
  const who = listText(ids.map(id => names[id] || t('sync.unnamedInText')))
  switch (type) {
    case 'missing':
      return {
        title: t('sync.missingTitle'),
        text: t('sync.missing', { names: who }),
      }
    case 'older':
      return {
        title: t('sync.olderTitle'),
        text: t('sync.older', { names: who }),
      }
    case 'unreadable':
      return {
        title: t('sync.unreadableTitle'),
        text: t('sync.unreadable', { names: who }),
      }
    case 'newer':
      return {
        title: t('sync.newerTitle'),
        text: t('sync.newer', { names: who }),
      }
    case 'removedChanged':
      return {
        title: t('sync.removedChangedTitle'),
        text: t('sync.removedChanged', { names: who }),
      }
    case 'lost':
      return {
        title: t('sync.lostTitle'),
        text: t('sync.lost'),
      }
    case 'back':
      return {
        title: t('sync.backTitle', { number: ids.length }),
        text: t('sync.back', {
          number: ids.length,
          names: listText(ids.map(id => names[id] || t('sync.unnamedEntryInText'))),
        }),
      }
  }
}

export interface PauseText {
  title: string
  text: string
  /** What the main button does. Without it, the user can only try again. */
  action?: 'review' | 'allow' | 'signIn' | 'join' | 'manage' | 'follow' | 'fix'
}

/** Why sync is paused, and what helps. */
export function pauseText(why: SyncPause, { address, type }: Pick<SyncView, 'address' | 'type'>): PauseText {
  const cloud = cloudOf(type)
  switch (why) {
    case 'ask':
      return {
        title: t('sync.askTitle'),
        text: t('sync.ask'),
        action: 'review',
      }
    case 'permission':
      return {
        ...cloud
          ? {
              title: t('sync.permissionCloudTitle'),
              text: t('sync.permissionCloud'),
            }
          : {
              title: t('sync.permissionTitle'),
              text: t('sync.permission', { address }),
            },
        action: 'allow',
      }
    case 'removed':
      return {
        title: t('sync.removedTitle'),
        text: t('sync.removed'),
        action: 'join',
      }
    case 'tooLarge':
      return {
        title: t('sync.vaultTooLargeTitle'),
        text: t('sync.vaultTooLarge'),
      }
    case 'tooLargeTogether':
      return {
        title: t('sync.togetherTooLargeTitle'),
        text: t('sync.togetherTooLarge'),
      }
    case 'newerVersion':
      return {
        title: t('sync.update'),
        text: t('sync.newerVersion'),
      }
    case 'moved':
      return {
        title: t('sync.elsewhereTitle'),
        text: t('sync.elsewhere'),
        action: 'follow',
      }
    case 'freshKeys':
      return {
        title: t('sync.freshKeysTitle'),
        text: t('sync.freshKeys'),
        action: 'join',
      }
    case 'signIn':
    case 'account':
      return {
        ...failureText(why, type),
        action: 'signIn',
      }
    case 'refused':
      if (cloud) {
        return {
          ...failureText(why, type),
          action: 'signIn',
        }
      }
      // The server never says why: another device removed this one, or the database is an older or a new one. While the
      // vault is here, joining it again changes nothing, and can use up the code.
      return type === 'server'
        ? {
            title: t('sync.refusedTitle', { storage: type }),
            text: t('sync.accessEnded'),
            action: 'manage',
          }
        : {
            title: t('sync.refusedTitle', { storage: type }),
            text: t('sync.refusedNow'),
            action: 'fix',
          }
    case 'gone':
      return {
        title: t('sync.goneTitle'),
        text: cloud
          ? t('sync.goneCloud', { cloud: cloud.name })
          : t('sync.gone', { address }),
        action: 'fix',
      }
    default:
      return failureText(why, type)
  }
}

/** What an address answered: while something is connected, and later. */
export function failureText(why: SyncFailure, type: StorageType): { title: string, text: string } {
  const isServer = type === 'server'
  const cloud = cloudOf(type)
  if (cloud) {
    const text = cloudText(why, type, cloud)
    if (text)
      return text
  }
  switch (why) {
    case 'offline':
      return {
        title: t('sync.noAnswerTitle'),
        text: t('sync.noAnswer'),
      }
    // Only Firefox says it here, about data for any storage.
    case 'permission':
      return {
        title: t('sync.permissionCloudTitle'),
        text: t('sync.permissionCloud'),
      }
    case 'slow':
      return {
        title: t('sync.lateTitle'),
        text: t('sync.late', { storage: type }),
      }
    case 'refused':
      return isServer
        ? {
            title: t('sync.refusedTitle', { storage: type }),
            text: t('sync.refusedServer'),
          }
        : {
            title: t('sync.keyRefusedTitle'),
            text: t('sync.keyRefused'),
          }
    case 'gone':
      return isServer
        ? {
            title: t('sync.notOnServerTitle'),
            text: t('sync.notOnServer'),
          }
        : {
            title: t('sync.nothingThereTitle'),
            text: t('sync.nothingThere'),
          }
    case 'conflict':
    case 'busy':
      return {
        title: t('sync.storageBusyTitle'),
        text: t('sync.tryInMoment'),
      }
    case 'full':
      return {
        title: t('sync.fullTitle', { storage: type }),
        text: t('sync.full'),
      }
    case 'tooLarge':
      return {
        title: t('import.tooLargeTitle'),
        text: t('sync.tooLarge'),
      }
    case 'notStorage':
      return isServer
        ? {
            title: t('sync.notServerTitle'),
            text: t('sync.notServer'),
          }
        : {
            title: t('sync.notStorageTitle'),
            text: t('sync.notStorage'),
          }
    case 'clock':
      return {
        title: t('sync.clockTitle'),
        text: t('sync.clock'),
      }
    case 'region':
      return {
        title: t('sync.regionTitle'),
        text: t('sync.region'),
      }
    case 'account':
      return {
        title: t('sync.accountTitle'),
        text: t('sync.account'),
      }
    case 'signIn':
      return {
        title: t('sync.signInTitle'),
        text: t('sync.signInText'),
      }
    case 'code':
      return {
        title: t('sync.codeTitle'),
        text: t('sync.code'),
      }
    case 'taken':
      return {
        title: t('sync.takenTitle'),
        text: t('sync.taken'),
      }
  }
}

/** What only such a service says, or says in another way than a storage of the user. */
function cloudText(why: SyncFailure, type: StorageType, { name: cloud, owner }: Cloud): { title: string, text: string } | null {
  switch (why) {
    case 'offline':
      return {
        title: t('sync.cloudOfflineTitle', { owner }),
        text: t('sync.cloudOffline'),
      }
    case 'slow':
    case 'busy':
    case 'conflict':
      return {
        title: t('sync.cloudBusyTitle', { cloud }),
        text: t('sync.tryInMoment'),
      }
    case 'refused':
      return {
        title: t('sync.cloudRefusedTitle', { owner }),
        text: t('sync.cloudRefused', { storage: type }),
      }
    case 'gone':
      return {
        title: t('sync.cloudGoneTitle'),
        text: t('sync.cloudGone', { cloud }),
      }
    case 'full':
      return {
        title: t('sync.cloudFullTitle', { owner }),
        text: t('sync.full'),
      }
    case 'notStorage':
      return {
        title: t('sync.cloudNotStorageTitle', { cloud }),
        text: t('sync.cloudNotStorage'),
      }
    case 'account':
      return {
        title: t('sync.cloudAccountTitle', { owner }),
        text: t('sync.cloudAccount'),
      }
    case 'signIn':
      return {
        title: t('sync.cloudSignInTitle', { owner }),
        text: t('sync.cloudSignIn', { owner }),
      }
    default:
      return null
  }
}

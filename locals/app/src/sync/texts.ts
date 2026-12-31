import type { CloudType, StorageType, SyncFailure } from '@local/ui'
import type { VaultErrorCode } from '../vault/protocol'
import type { SignInProblem } from './sign-in'
import { t } from '@local/locales'
import { CLOUDS, failureText } from '@local/ui'
import { errorText } from '../vault/texts'

export interface Said { title: string, text: string }

/** Why a vault was not joined, with the kit, a strict one also with the password. `null`: nothing was typed yet. */
export function joinText(code: VaultErrorCode, by: 'password' | 'kit' | 'strict' | null): Said {
  const title = t('lock.notOpened')
  switch (code) {
    case 'WrongCredential':
      return {
        title,
        text: by === 'password'
          ? t('syncSetup.wrongPassword')
          : t('syncSetup.wrongKit'),
      }
    case 'TypingMistake':
      return {
        title,
        text: t('errors.typingMistake'),
      }
    case 'NeedsNewerVersion':
      return {
        title: t('sync.update'),
        text: by === 'password'
          ? t('syncSetup.joinNewerPassword')
          : t(by === 'strict'
              ? 'syncSetup.joinNewerStrict'
              : 'syncSetup.joinNewer'),
      }
    case 'StorageChanged':
      return {
        title: t('syncSetup.behindTitle'),
        text: t('syncSetup.behind'),
      }
    case 'WrongPlace':
      return {
        title,
        text: t('syncSetup.otherVault'),
      }
    case 'NotFound':
    case 'Damaged':
      return {
        title,
        text: t('syncSetup.noFile'),
      }
    case 'NotOpen':
      return {
        title: t('syncSetup.tookLongTitle'),
        text: t('syncSetup.tookLong'),
      }
    case 'DiskFull':
      return {
        title: t('syncSetup.notSavedTitle'),
        text: t('common.noSpace'),
      }
    default:
      return {
        title,
        text: errorText(code),
      }
  }
}

/** Why a vault does not move to a folder of S3 where it was before. */
export function notEmptyText(): Said {
  return {
    title: t('syncSetup.notEmptyTitle'),
    text: t('syncSetup.notEmpty'),
  }
}

/** Why a vault that moves is still where it was, if that is because of the place where it is now. */
export function moveText(why: SyncFailure): Said {
  return [
    'offline',
    'slow',
    'refused',
    'gone',
    'signIn',
    'account',
  ].includes(why)
    ? {
        title: t('syncSetup.oldSilentTitle'),
        text: t('syncSetup.oldSilent'),
      }
    : {
        title: t('syncSetup.oldProblemTitle'),
        text: t('syncSetup.oldProblem'),
      }
}

export function updateText(code: VaultErrorCode): Said {
  const title = t('common.nothingChanged')
  switch (code) {
    case 'Damaged':
    case 'UnknownFormat':
      return {
        title: t('syncSetup.notWholeUpdateTitle'),
        text: t('syncSetup.notWholeUpdate'),
      }
    case 'NeedsNewerVersion':
      return {
        title: t('sync.update'),
        text: t('syncSetup.updateNewer'),
      }
    case 'WrongPlace':
      return {
        title,
        text: t('syncSetup.updateOtherVault'),
      }
    default:
      return {
        title,
        text: errorText(code),
      }
  }
}

/** What became of the place that the vault has left. */
export function leaveText(result: { left: number | null } | SyncFailure | 'ask' | 'stopped' | 'newerVersion' | 'waiting' | 'unread' | null, files: boolean): string {
  if (result !== null && typeof result === 'object') {
    if (!files)
      return t('syncSetup.oldLeft')
    if (result.left === null)
      return t('syncSetup.oldNoAccess')
    return result.left
      ? t('syncSetup.oldDeletedExcept', { number: result.left })
      : t('syncSetup.oldDeleted')
  }
  if (result === 'newerVersion') {
    return t('sync.titleAndText', {
      title: t('sync.update'),
      text: t('syncSetup.newerThere'),
    })
  }
  if (result === 'unread')
    return t('syncSetup.oldUnread')
  if (result === 'waiting')
    return t('syncSetup.oldWaiting')
  return result === 'offline' || result === 'slow'
    ? t('syncSetup.oldOffline')
    : t('syncSetup.oldNotAll')
}

/** Why there is no pairing code. */
export function pairingText(why: SyncFailure | 'ask' | 'stopped' | null, type: StorageType): Said {
  if (why === 'ask' || why === 'stopped') {
    return {
      title: t('sync.paused'),
      text: t('sync.pausedText'),
    }
  }
  return why
    ? failureText(why, type)
    : {
        title: t('syncSetup.noCodeTitle'),
        text: t('common.somethingWrong'),
      }
}

/** Why sync is still on here after "On all devices". */
export function stopText(why: SyncFailure | 'ask' | 'stopped' | 'newerVersion' | null, type: StorageType): Said {
  const title = t('syncSetup.stillOn')
  if (why === 'newerVersion') {
    return {
      title,
      text: t('syncSetup.newerThere'),
    }
  }
  if (why === 'conflict') {
    return {
      title,
      text: type !== 'server'
        ? t('syncSetup.conflictStorage')
        : t('syncSetup.conflictServer'),
    }
  }
  return unfinished(why, type, title, type === 'server'
    ? t('syncSetup.stopServer')
    : t('syncSetup.stopStorage'))
}

/** Why a device is still in the vault. */
export function removeText(why: SyncFailure | 'ask' | 'stopped' | null, type: StorageType): Said {
  return unfinished(why, type, t('sync.notRemoved'), type === 'server'
    ? t('sync.removeServer')
    : t('sync.removeStorage'))
}

function unfinished(why: SyncFailure | 'ask' | 'stopped' | null, type: StorageType, title: string, state: string): Said {
  if (why === 'ask' || why === 'stopped') {
    return {
      title,
      text: t('sync.unfinishedPaused', { state }),
    }
  }
  const said = why && failureText(why, type)
  return {
    title,
    text: said
      ? t('sync.unfinished', { state, ...said })
      : t('sync.unfinishedFailed', { state }),
  }
}

/** Why nobody is signed in now. */
export function signInText(why: SignInProblem, type: CloudType, account: string | null): Said {
  const { owner } = CLOUDS[type]
  switch (why) {
    case 'closed':
      return {
        title: t('sync.notSignedInTitle'),
        text: t('sync.notSignedIn', { owner }),
      }
    case 'notAllowed':
      return failureText('refused', type)
    case 'account':
      return {
        title: t('sync.cloudAccountTitle', { owner }),
        text: account
          ? t('sync.signInTo', { account })
          : t('sync.signInToThat'),
      }
    default:
      return failureText(why, type)
  }
}

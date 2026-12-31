import type { Key } from '@local/locales'
import type { PopupProblem } from '../model'
import { t } from '@local/locales'
import { address } from '../entry/texts'
import { unreadableText } from '../locked/texts'

export interface ProblemText {
  title: string
  text: string
  /** What can be done about it here. Without one, it can only be put away. */
  action?: string
}

/** A copied computer or browser profile is a device of its own, but has the name of the other one. */
export function sameName(name: string): { title: string, text: string } {
  return {
    title: name
      ? t('popup.sameNameTitle', { name })
      : t('popup.sameNameNone'),
    text: t('popup.sameNameText'),
  }
}

const actions = {
  pageChanged: 'popup.checkPage',
  noAnswer: 'popup.checkPage',
  notCleared: 'popup.clearNow',
  noSecondCopy: 'popup.writeAgain',
  oldPasswordOpens: 'common.tryAgain',
  mayBeRemoved: 'common.exportBackup',
  sameName: 'popup.renameOrLook',
} as const satisfies Partial<Record<PopupProblem['type'], Key>>

function aboutOf(problem: PopupProblem): { title: string, text: string } {
  switch (problem.type) {
    case 'sameName':
      return sameName(problem.name)
    case 'unreadable':
      return unreadableText(problem.field, problem.name)
    case 'otherPart':
      return {
        title: t('popup.otherPartTitle', {
          website: address(problem.address),
        }),
        text: t('popup.noFieldText'),
      }
    default:
      return {
        title: t(`popup.${problem.type}Title`),
        text: t(`popup.${problem.type}Text`),
      }
  }
}

export function problemText(problem: PopupProblem): ProblemText {
  const { type } = problem
  return {
    ...aboutOf(problem),
    action: type in actions
      ? t(actions[type as keyof typeof actions])
      : undefined,
  }
}

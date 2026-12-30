import type { Installation } from '../src/index'

interface State {
  installation: Installation
  /** Without it, there is no vault yet. */
  notice?: { missing?: 'copy' | 'kit', update?: 'ready' | 'working' | 'refused' }
}

/** By the state in the address of the page */
export const webStates: Record<string, State> = {
  first: { installation: 'none' },
  firstPrompt: { installation: 'prompt' },
  firstHome: { installation: 'home' },
  firstDock: { installation: 'dock' },
  canDelete: {
    installation: 'none',
    notice: { missing: 'copy' },
  },
  canDeleteHome: {
    installation: 'home',
    notice: { missing: 'copy' },
  },
  canDeleteDock: {
    installation: 'dock',
    notice: { missing: 'copy' },
  },
  canDeleteKit: {
    installation: 'installed',
    notice: { missing: 'kit' },
  },
  update: {
    installation: 'installed',
    notice: { update: 'ready' },
  },
  updating: {
    installation: 'installed',
    notice: { update: 'working' },
  },
  refused: {
    installation: 'installed',
    notice: { update: 'refused' },
  },
  both: {
    installation: 'none',
    notice: { missing: 'copy', update: 'ready' },
  },
}

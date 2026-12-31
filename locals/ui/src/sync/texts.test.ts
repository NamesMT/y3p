import type { SyncView } from '../model'
import { describe, expect, it } from 'vitest'
import { lines } from '../../dev/sync-data'
import { lastSyncText, noteText, offlineText, pauseText, syncText } from './texts'

const MINUTE = 60_000
const now = new Date(2026, 11, 28, 12).getTime()

describe('sync texts', () => {
  it('says when', () => {
    expect([
      -5,
      0,
      1,
      59,
      60,
      150,
      23 * 60 + 59,
      24 * 60,
    ].map(minutes => syncText({ ...lines.synced!, at: now - minutes * MINUTE }, now).text)).toEqual([
      'Synced just now',
      'Synced just now',
      'Synced a minute ago',
      'Synced 59 minutes ago',
      'Synced an hour ago',
      'Synced 2 hours ago',
      'Synced 23 hours ago',
      'Synced on 27\u00A0December',
    ])
  })

  it('says when the last sync was, also long ago', () => {
    expect(lastSyncText(null, now)).toBe('Not yet')
    expect(lastSyncText(now - 5 * MINUTE, now)).toBe('28\u00A0December, 11:55 (5 minutes ago)')
    expect(lastSyncText(now - 3 * 24 * 60 * MINUTE, now)).toBe('25\u00A0December, 12:00')
  })

  it('tells a computer without network from a storage that does not answer', () => {
    const line = (why: 'device' | 'unreachable' | 'slow' | 'busy', type: 'server' | 's3') =>
      syncText({
        ...lines.offline!,
        type,
        state: { type: 'offline', why, next: now },
      }, now)
    expect(line('device', 'server').text).toBe('Offline. Changes stay on this device.')
    expect(line('unreachable', 'server').text).toBe('Can’t connect to the server')
    expect(line('unreachable', 's3').text).toBe('Can’t connect to the storage')
    expect(line('slow', 's3').text).toBe('The storage doesn’t answer in time')
    expect(line('busy', 'server')).toEqual({ text: 'The server is busy', asks: false })
  })

  it('says when it tries again', () => {
    expect([-1, 1, 59_000, MINUTE, 2 * MINUTE].map(ms =>
      offlineText({ type: 'offline', why: 'busy', next: now + ms }, 'server', now).split('. ').at(-1))).toEqual([
      'y3p tries again by itself.',
      'y3p tries again in less than a minute.',
      'y3p tries again in less than a minute.',
      'y3p tries again in 1 minute.',
      'y3p tries again in 2 minutes.',
    ])
  })

  it('claims to be synced only if it is', () => {
    for (const [state, line] of Object.entries(lines)) {
      const isSynced = [
        'synced',
        'first',
        's3',
        'drive',
        'oneDrive',
        'busy',
        'notes',
        'moving',
        'allMoved',
        'sameName',
      ].includes(state)
      if (line)
        expect(syncText(line, now).text.startsWith('Synced'), state).toBe(isSynced)
    }
  })

  it('asks for the new password before anything else', () => {
    const paused: SyncView = { ...lines.removed!, newPassword: true, newKit: true }
    expect(syncText(paused, now)).toEqual({ text: 'Confirm the new master password', asks: true })
  })

  it('names what a note is about', () => {
    const { notes, devices } = lines.notes!
    expect(syncText(lines.notes!, now).asks).toBe(true)
    expect(noteText(notes[0]!, devices).text).toContain('It is from Chrome on Windows and a device without a name.')
    expect(noteText(notes.at(-1)!, { e1: 'GitHub', e2: 'Google' })).toEqual({
      title: '2 erased entries are back',
      text: 'Another device had changed them before it knew: GitHub and Google. Erase again what you don’t need.',
    })
  })

  it('offers no new device to one that the server refuses: the vault has to go first', () => {
    const { address } = lines.refused!
    expect(pauseText('refused', { type: 'server', address })).toMatchObject({
      title: 'The server refuses this device',
      action: 'manage',
    })
    expect(pauseText('refused', { type: 's3', address }).action).toBe('fix')
    // The new vault can stand beside the one that is here.
    for (const why of ['removed', 'freshKeys'] as const)
      expect(pauseText(why, { type: 'server', address }).action).toBe('join')
  })

  it('has words for every reason', () => {
    for (const line of Object.values(lines)) {
      if (line?.state.type !== 'paused')
        continue
      for (const type of ['server', 's3'] as const) {
        const { title, text } = pauseText(line.state.why, { type, address: line.address })
        expect([title, text].every(Boolean), line.state.why).toBe(true)
      }
    }
  })
})

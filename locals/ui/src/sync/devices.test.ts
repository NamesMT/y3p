import { expect, it } from 'vitest'
import { devices } from '../../dev/sync-data'
import { addedThrough, deviceNameOf, perhapsThrough } from './devices'

const idsOf = (id: string) => addedThrough(devices, id).map(({ id }) => id)

it('finds what a device added, also through others, but never this one', () => {
  expect(idsOf('b2')).toEqual(['c3', 'd4'])
  expect(idsOf('d4')).toEqual([])
  const circle = devices.map(device => device.id === 'a1'
    ? { ...device, addedBy: 'd4' }
    : device)
  expect(addedThrough(circle, 'c3').map(({ id }) => id)).toEqual(['d4'])
})

it('finds what could have come in through a device by way of one that is gone', () => {
  const some = [
    ...devices,
    { ...devices[2]!, id: 'a7', addedBy: 'e5' },
    {
      ...devices[2]!,
      id: 'a8',
      addedBy: 'f7',
      lostAdder: 'known' as const,
    },
  ]
  const idsOf = (...args: Parameters<typeof perhapsThrough> extends [unknown, ...infer A] ? A : never) => perhapsThrough(some, ...args).map(({ id }) => id)
  expect(idsOf('b2')).toEqual(['e5', 'a7', 'a8'])
  expect(idsOf('b2', ['unknown'])).toEqual(['e5', 'a7'])
  // What it added itself is certain.
  expect(idsOf('e5')).toEqual(['a8'])
})

it('has a name for every device', () => {
  expect(deviceNameOf(devices, 'd4')).toBe('Unknown device')
  expect(deviceNameOf([
    { ...devices[0]!, name: '' },
  ], 'a1')).toBe('Device without a name')
})

import type { BackupView, KitView, NewKitView } from '../src/index'

// Invented. The code is the example of spec/codes.md, section 3, drawn by another program.
const code = '2G008-20C20-A1G71-04GM2-RC1M7-0ZRRW'
const rows = [
  '1111111001101101101111111',
  '1000001000010100001000001',
  '1011101010110011101011101',
  '1011101010010000101011101',
  '1011101011011101001011101',
  '1000001010101001001000001',
  '1111111010101010101111111',
  '0000000010001001100000000',
  '1011111000100111001111100',
  '0011000100100001001001001',
  '1101001010010010110111001',
  '1010100110011111011100001',
  '0111011000101000111011101',
  '1000100111100010000000000',
  '1010111000011000000101000',
  '1011110011010001010100000',
  '1000111010011000111111011',
  '0000000011001011100011001',
  '1111111000101001101011100',
  '1000001011101111100010111',
  '1011101010101011111110001',
  '1011101011001101000001011',
  '1011101011001011001001101',
  '1000001000001111111011000',
  '1111111010011100011110001',
]
const drawing = {
  size: rows.length,
  dark: Uint8Array.from(rows.join(''), Number),
}

export function newKit(kind: 'normal' | 'strict'): NewKitView {
  return { id: '7M2K', kind, code, drawing }
}

export const then = Date.UTC(2026, 11, 25, 12)
export const savedKit: KitView = { id: '7M2K', kind: 'normal', createdAt: then }
export const file = 'y3p-2026-12-25-0915-7M2K.y3p'
export const counts = { code: 11, password: 3, token: 2 }

export const backups: Record<string, BackupView> = {
  none: { state: 'none', kitSaved: false },
  kit: { state: 'none', kitSaved: true },
  behind: {
    state: 'behind',
    entries: 3,
    others: 4,
    exportedAt: then,
  },
  fine: { state: 'fine', exportedAt: then },
  unknown: { state: 'unknown', exportedAt: then },
}

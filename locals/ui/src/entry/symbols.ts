import type { Key } from '@local/locales'
import type { Component } from 'vue'
import { t } from '@local/locales'
import {
  Cloud,
  Code,
  Gamepad2,
  Globe,
  House,
  KeyRound,
  Landmark,
  Mail,
  MessageSquare,
  Package,
  Shield,
  ShoppingCart,
  Star,
} from '@lucide/vue'

/** All but the one with a value */
type SymbolName = Exclude<Extract<Key, `symbols.${string}`>, 'symbols.close'>

/**
 * The built-in symbols by the name that an entry stores as its icon. One letter or emoji is stored as it is, so
 * the names have more. The names are in vaults and in `spec/format.md`, "Known fields": one can be added there
 * and here, but never changed.
 */
export const symbols: Readonly<Record<string, { label: SymbolName, picture: Component }>> = {
  code: { label: 'symbols.code', picture: Code },
  cloud: { label: 'symbols.cloud', picture: Cloud },
  chat: { label: 'symbols.chat', picture: MessageSquare },
  mail: { label: 'symbols.mail', picture: Mail },
  box: { label: 'symbols.box', picture: Package },
  bank: { label: 'symbols.bank', picture: Landmark },
  cart: { label: 'symbols.cart', picture: ShoppingCart },
  game: { label: 'symbols.game', picture: Gamepad2 },
  home: { label: 'symbols.home', picture: House },
  key: { label: 'symbols.key', picture: KeyRound },
  shield: { label: 'symbols.shield', picture: Shield },
  globe: { label: 'symbols.globe', picture: Globe },
  star: { label: 'symbols.star', picture: Star },
}

/** What the user calls it. A letter or an emoji is its own name, and so is a symbol of a later version. */
export function iconName(icon: string): string {
  return Object.hasOwn(symbols, icon)
    ? t(symbols[icon]!.label)
    : icon
}

const characters = new Intl.Segmenter()

/** The first character as people count them, so an emoji stays whole. */
export function firstCharacter(text: string): string {
  const [first] = characters.segment(text.trim())
  return first?.segment ?? ''
}

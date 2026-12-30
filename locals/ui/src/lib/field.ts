import type { ComputedRef, InjectionKey } from 'vue'
import { inject } from 'vue'

/** The attributes that join the control in a `Field` to its label, hint and error. */
export interface FieldAttributes {
  'id': string
  'aria-labelledby': string
  'aria-describedby'?: string
  'aria-invalid'?: true
  'aria-required'?: true
}

export const fieldKey: InjectionKey<ComputedRef<FieldAttributes>> = Symbol('field')

/** Of the `Field` around a control. Outside of one, the control needs a name of its own. */
export function useField(): ComputedRef<FieldAttributes> | undefined {
  return inject(fieldKey, undefined)
}

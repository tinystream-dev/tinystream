// SPDX-License-Identifier: AGPL-3.0-or-later

import { useRef } from 'react'

export function useLatest<T>(value: T) {
  const ref = useRef(value)
  ref.current = value
  return ref
}

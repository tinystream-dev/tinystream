// SPDX-License-Identifier: AGPL-3.0-or-later

import { expect, test } from 'bun:test'
import { attachScrollbar } from '../src/components/Scrollbars'

class Panel extends EventTarget {
  isConnected = true
  scrollHeight = 1000
  clientHeight = 300
  constructor(public scrollTop: number, public right: number) { super() }
  getBoundingClientRect() { return { top: 0, bottom: 300, right: this.right } }
}

for (const end of ['pointerup', 'pointercancel', 'lostpointercapture']) {
  test(`scrollbar keeps the dragged panel until ${end}`, () => {
    const doc = new EventTarget()
    const bar = Object.assign(new EventTarget(), {
      dataset: {} as Record<string, string>, style: { transform: '' }, setPointerCapture() {},
    })
    let frame: FrameRequestCallback | undefined
    const globals = {
      document: doc, Element: Panel, innerHeight: 600,
      window: Object.assign(new EventTarget(), { setTimeout: () => 0 }),
      requestAnimationFrame: (fn: FrameRequestCallback) => { frame = fn; return 1 },
      cancelAnimationFrame() {},
    }
    const original = Object.getOwnPropertyDescriptors(globalThis)
    const scroll = (panel: Panel) => {
      doc.dispatchEvent(Object.defineProperty(new Event('scroll'), 'target', { value: panel }))
      frame?.(0)
      frame = undefined
    }
    const pointer = (type: string, clientY: number, pointerId = 1) =>
      bar.dispatchEvent(Object.assign(new Event(type), { clientY, pointerId, button: 0 }))
    let detach: (() => void) | undefined
    try {
      Object.assign(globalThis, globals)
      detach = attachScrollbar(bar as unknown as HTMLDivElement)
      const a = new Panel(50, 400)
      const b = new Panel(250, 800)
      scroll(a)
      pointer('pointerdown', 100)
      pointer('pointermove', 105)
      expect(a.scrollTop).toBeCloseTo(67, 0)
      scroll(b)
      pointer('pointermove', 120, 2)
      pointer('pointerup', 120, 2)
      expect(a.scrollTop).toBeCloseTo(67, 0)
      pointer('pointermove', 110)
      expect(a.scrollTop).toBeCloseTo(84, 0)
      expect(b.scrollTop).toBe(250)
      expect(bar.style.transform).toContain('397px')
      pointer(end, 110)
      scroll(b)
      expect(bar.style.transform).toContain('797px')
      pointer('pointermove', 115)
      expect(b.scrollTop).toBe(250)
    } finally {
      detach?.()
      for (const key of Object.keys(globals)) {
        if (original[key]) Object.defineProperty(globalThis, key, original[key])
        else Reflect.deleteProperty(globalThis, key)
      }
    }
  })
}

// SPDX-License-Identifier: AGPL-3.0-or-later

import { createPortal } from 'react-dom'

/** How long the bar stays after scrolling stops, how near the edge the pointer calls it back, and its shortest length. */
const IDLE = 1000
const REACH = 16
const SHORTEST = 28
const INSET = 3

/** What scrolls `el` up and down: its nearest scrolling ancestor, or else the page. */
function scroller(el: Element | null): Element | null {
  for (let e = el; e && e !== document.body && e !== document.documentElement; e = e.parentElement) {
    if (e.scrollHeight > e.clientHeight + 1) {
      const y = getComputedStyle(e).overflowY
      if (y === 'auto' || y === 'scroll') return e
    }
  }
  const page = document.scrollingElement
  return page && page.scrollHeight > page.clientHeight + 1 ? page : null
}

/** Where the bar runs along `el`, on screen. */
function track(el: Element) {
  if (el === document.scrollingElement) return { top: 0, bottom: innerHeight, right: innerWidth }
  const r = el.getBoundingClientRect()
  return { top: Math.max(r.top, 0), bottom: Math.min(r.bottom, innerHeight), right: r.right }
}

export function attachScrollbar(bar: HTMLDivElement | null) {
  if (!bar) return
  let target: Element | null = null
  let timer = 0
  let frame = 0
  let near = false
  let drag: { target: Element; pointerId: number; y: number; top: number; ratio: number } | null = null
  let pointer: PointerEvent | null = null
  let moving = 0
  let ratio = 1

  const hide = () => {
    clearTimeout(timer)
    if (near || drag || bar.matches(':hover')) timer = window.setTimeout(hide, IDLE)
    else delete bar.dataset.on
  }
  const place = () => {
    frame = 0
    if (!target?.isConnected) return void delete bar.dataset.on
    const { top, bottom, right } = track(target)
    const span = bottom - top - INSET * 2
    const range = target.scrollHeight - target.clientHeight
    if (span < SHORTEST * 2 || range <= 0) return void delete bar.dataset.on
    const length = Math.max(SHORTEST, (span * target.clientHeight) / target.scrollHeight)
    ratio = range / (span - length)
    bar.style.height = `${length}px`
    bar.style.transform = `translate(calc(${right - INSET}px - 100%), ${top + INSET + target.scrollTop / ratio}px)`
    bar.dataset.on = ''
  }
  const show = (el: Element) => {
    if (drag && drag.target !== el) return
    target = el
    frame ||= requestAnimationFrame(place)
    clearTimeout(timer)
    timer = window.setTimeout(hide, IDLE)
  }

  const onScroll = (e: Event) => {
    const el = e.target instanceof Element ? e.target : document.scrollingElement
    // Rows that only scroll sideways have their own arrows.
    if (el && el.scrollHeight > el.clientHeight + 1) show(el)
  }
  // Looking for the edge measures the page, so it's done once a frame at most, for wherever the
  // pointer ended up.
  const onMove = (e: PointerEvent) => {
    if (drag || e.pointerType !== 'mouse' || e.target === bar) return
    pointer = e
    moving ||= requestAnimationFrame(nearby)
  }
  const nearby = () => {
    moving = 0
    const e = pointer
    if (!e || drag) return
    const el = scroller(e.target as Element)
    const was = near
    if (el) {
      const { top, bottom, right } = track(el)
      near = right - e.clientX <= REACH && e.clientX <= right && e.clientY >= top && e.clientY <= bottom
    } else near = false
    if (near && el) show(el)
    else if (was) hide()
  }
  const onResize = () => bar.dataset.on !== undefined && (frame ||= requestAnimationFrame(place))

  const onDown = (e: PointerEvent) => {
    if (drag || !target || e.button !== 0) return
    // Popovers close on presses outside them, and the bar isn't inside.
    e.stopPropagation()
    e.preventDefault()
    bar.setPointerCapture(e.pointerId)
    drag = { target, pointerId: e.pointerId, y: e.clientY, top: target.scrollTop, ratio }
    bar.dataset.drag = ''
  }
  const onDrag = (e: PointerEvent) => {
    if (drag && drag.pointerId === e.pointerId) drag.target.scrollTop = drag.top + (e.clientY - drag.y) * drag.ratio
  }
  const onUp = (e: PointerEvent) => {
    if (!drag || drag.pointerId !== e.pointerId) return
    clearTimeout(timer)
    drag = null
    delete bar.dataset.drag
    timer = window.setTimeout(hide, IDLE)
  }

  document.addEventListener('scroll', onScroll, { capture: true, passive: true })
  document.addEventListener('pointermove', onMove, { passive: true })
  window.addEventListener('resize', onResize)
  bar.addEventListener('pointerdown', onDown)
  bar.addEventListener('pointermove', onDrag)
  bar.addEventListener('pointerup', onUp)
  bar.addEventListener('pointercancel', onUp)
  bar.addEventListener('lostpointercapture', onUp)
  bar.addEventListener('pointerleave', hide)
  return () => {
    clearTimeout(timer)
    cancelAnimationFrame(frame)
    cancelAnimationFrame(moving)
    document.removeEventListener('scroll', onScroll, { capture: true })
    document.removeEventListener('pointermove', onMove)
    window.removeEventListener('resize', onResize)
    bar.removeEventListener('pointerdown', onDown)
    bar.removeEventListener('pointermove', onDrag)
    bar.removeEventListener('pointerup', onUp)
    bar.removeEventListener('pointercancel', onUp)
    bar.removeEventListener('lostpointercapture', onUp)
    bar.removeEventListener('pointerleave', hide)
  }
}

/**
 * Scrollbars of our own, since every browser and desktop draws theirs
 * differently (they're hidden in styles.css). Whatever's scrolling gets a
 * thin bar over its edge while it moves, or while the pointer comes near
 * the edge, and the bar can be dragged. The scrolling itself stays the
 * browser's.
 */
export function Scrollbars() {
  if (typeof document === 'undefined') return null
  return createPortal(
    <div
      ref={attachScrollbar}
      aria-hidden
      className="pointer-events-none fixed top-0 left-0 z-[70] w-1.5 touch-none rounded-full bg-scrollbar opacity-0 transition-[opacity,width,background-color] duration-200 hover:w-2 hover:bg-ink-3 data-[drag]:w-2 data-[drag]:bg-ink-3 data-[on]:pointer-events-auto data-[on]:opacity-100"
    />,
    document.body,
  )
}

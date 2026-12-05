// SPDX-License-Identifier: AGPL-3.0-or-later
// The player's chrome that the clip player shows too: its buttons, the HUD,
// the volume and the timeline with its preview frames.

import { RotateCcw, RotateCw, Pause, Play, Volume1, Volume2, VolumeX } from 'lucide-react'
import { type ReactNode, useEffect, useRef, useState } from 'react'
import { clock } from '@tinystream/shared/format'
import { Squircle } from '../components/Squircle'
import { useTip } from '../components/ui'
import type { Chapter } from '../lib/api'

export type Hud = { kind: 'seek' | 'volume' | 'play' | 'pause' | 'speed'; amount?: number; text?: string; key: number }

/** A quiet confirmation of what just happened, fading as it appears. */
export function HudView({ hud }: { hud: Hud }) {
  if (hud.kind === 'seek') {
    const back = (hud.amount ?? 0) < 0
    return (
      <div className={`pointer-events-none absolute inset-y-0 flex items-center ${back ? 'left-[12%]' : 'right-[12%]'}`}>
        <div key={hud.key} className="flex flex-col items-center gap-1 text-media-ink animate-[pop_160ms_ease-out]">
          <span className="grid size-16 place-items-center rounded-full bg-media-shade/45 backdrop-blur-md">
            {back ? <RotateCcw className="size-7" /> : <RotateCw className="size-7" />}
          </span>
          <span className="text-sm font-medium tabular [text-shadow:0_1px_4px_color-mix(in_srgb,var(--color-media-shade)_60%,transparent)]">
            {back ? '−' : '+'}
            {Math.abs(hud.amount ?? 0)} s
          </span>
        </div>
      </div>
    )
  }
  if (hud.kind === 'volume') {
    const v = hud.amount ?? 0
    const Icon = v === 0 ? VolumeX : v < 0.5 ? Volume1 : Volume2
    return (
      <div className="pointer-events-none absolute inset-x-0 top-[12%] flex justify-center">
        <div className="flex items-center gap-3 rounded-full bg-media-shade/55 px-4 py-2.5 text-media-ink backdrop-blur-md">
          <Icon className="size-4.5" />
          <div className="h-1 w-36 overflow-hidden rounded-full bg-media-ink/20">
            <div className="h-full bg-media-ink transition-[width] duration-150" style={{ width: `${v * 100}%` }} />
          </div>
          <span className="w-8 text-right text-xs tabular">{Math.round(v * 100)}</span>
        </div>
      </div>
    )
  }
  if (hud.kind === 'speed') {
    return (
      <div className="pointer-events-none absolute inset-x-0 top-[12%] flex justify-center">
        <span className="rounded-full bg-media-shade/55 px-4 py-2 text-sm font-medium text-media-ink tabular backdrop-blur-md">{hud.text}</span>
      </div>
    )
  }
  return (
    <div className="pointer-events-none absolute inset-0 grid place-items-center">
      <span key={hud.key} className="grid size-20 animate-[flash_600ms_ease-out_forwards] place-items-center rounded-full bg-media-shade/45 text-media-ink backdrop-blur-md">
        {hud.kind === 'play' ? <Play className="size-8 fill-current" /> : <Pause className="size-8 fill-current" />}
      </span>
    </div>
  )
}

export function ChromeButton({
  label,
  onClick,
  children,
  active,
  disabled,
}: {
  label: string
  onClick: () => void
  children: ReactNode
  active?: boolean
  disabled?: boolean
}) {
  const { props, tip } = useTip(label)
  return (
    <Squircle
      as="button"
      radius={10}
      aria-label={label}
      onClick={onClick}
      disabled={disabled}
      className={`grid size-10 place-items-center text-media-ink/85 transition-colors hover:bg-media-ink/10 hover:text-media-ink disabled:pointer-events-none disabled:opacity-40 ${active ? 'bg-media-ink/10 text-media-ink' : ''}`}
      {...props}
    >
      {children}
      {tip}
    </Squircle>
  )
}

export function VolumeControl({
  volume,
  muted,
  setVolume,
  setMuted,
}: {
  volume: number
  muted: boolean
  setVolume: (v: number) => void
  setMuted: (fn: (m: boolean) => boolean) => void
}) {
  const Icon = muted || volume === 0 ? VolumeX : volume < 0.5 ? Volume1 : Volume2
  return (
    <div className="group flex items-center pointer-coarse:[&>input]:hidden">
      <ChromeButton label="Mute (m)" onClick={() => setMuted((m) => !m)}>
        <Icon className="size-5" />
      </ChromeButton>
      <input
        type="range"
        aria-label="Volume"
        min={0}
        max={1}
        step={0.01}
        value={muted ? 0 : volume}
        onChange={(e) => {
          setVolume(Number(e.target.value))
          setMuted(() => false)
        }}
        className="h-1 w-0 cursor-pointer appearance-none rounded-full bg-media-ink/25 opacity-0 accent-media-ink transition-all duration-200 group-hover:w-20 group-hover:opacity-100 focus:w-20 focus:opacity-100"
      />
    </div>
  )
}

export function Timeline({
  base,
  time,
  duration,
  buffered,
  chapters,
  onSeek,
}: {
  /** Where this video's endpoints live; without them, no frames on hover. */
  base?: string
  time: number
  duration: number
  buffered: [number, number][]
  chapters: Chapter[]
  onSeek: (t: number) => void
}) {
  const bar = useRef<HTMLDivElement>(null)
  const [hover, setHover] = useState<number | null>(null)
  const [drag, setDrag] = useState<number | null>(null)
  const at = (clientX: number) => {
    const r = bar.current!.getBoundingClientRect()
    return Math.max(0, Math.min(1, (clientX - r.left) / r.width)) * duration
  }
  const pct = (t: number) => (duration ? `${(t / duration) * 100}%` : '0%')
  const shown = drag ?? time

  // Chapters become segments with small gaps; without chapters, one segment.
  const segments = chapters.length > 1 ? chapters.map((c) => [c.start, c.end] as const) : [[0, duration] as const]
  const hoverChapter = hover !== null ? chapters.find((c) => hover >= c.start && hover < c.end) : undefined

  return (
    <div
      ref={bar}
      className="group relative flex h-5 cursor-pointer items-center"
      onPointerMove={(e) => {
        setHover(at(e.clientX))
        if (drag !== null) setDrag(at(e.clientX))
      }}
      onPointerLeave={() => setHover(null)}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId)
        setDrag(at(e.clientX))
      }}
      onPointerUp={(e) => {
        if (drag !== null) onSeek(at(e.clientX))
        setDrag(null)
      }}
      role="slider"
      aria-label="Seek"
      aria-valuemin={0}
      aria-valuemax={duration}
      aria-valuenow={Math.round(time)}
    >
      {segments.map(([s, e], i) => (
        <div
          key={i}
          className="absolute h-1 overflow-hidden rounded-full bg-media-ink/20 transition-[height] duration-150 group-hover:h-1.5"
          style={{ left: pct(s), width: `calc(${pct(e - s)} - ${i < segments.length - 1 ? 3 : 0}px)` }}
        >
          {buffered.map(([bs, be], j) => {
            const from = Math.max(bs, s)
            const to = Math.min(be, e)
            if (to <= from) return null
            return (
              <div
                key={j}
                className="absolute inset-y-0 bg-media-ink/25"
                style={{ left: `${((from - s) / (e - s)) * 100}%`, width: `${((to - from) / (e - s)) * 100}%` }}
              />
            )
          })}
          <div
            className="absolute inset-y-0 left-0 bg-media-ink"
            style={{ width: `${Math.max(0, Math.min(1, (shown - s) / (e - s))) * 100}%` }}
          />
        </div>
      ))}
      <div
        className="absolute size-3.5 -translate-x-1/2 rounded-full bg-media-ink opacity-0 shadow-[0_0_0_4px_color-mix(in_srgb,var(--color-media-ink)_15%,transparent)] transition-opacity group-hover:opacity-100"
        style={{ left: pct(shown) }}
      />
      {hover !== null && (
        <div
          className="pointer-events-none absolute bottom-6 -translate-x-1/2 text-center text-xs whitespace-nowrap text-media-ink tabular"
          style={{ left: `clamp(5.5rem, ${pct(hover)}, calc(100% - 5.5rem))` }}
        >
          {base && <Preview base={base} at={hover} />}
          <span className="mt-1.5 inline-block rounded-lg bg-media-panel/90 px-2 py-1 backdrop-blur-md">
            {clock(hover)}
            {hoverChapter?.title && <span className="ml-1.5 text-media-ink/55">{hoverChapter.title}</span>}
          </span>
        </div>
      )}
    </div>
  )
}

const PREVIEW_STEP = 10

/**
 * A frame from around the hovered time. Frames come in 10 s steps so each is
 * made once; while the next one loads, the last one stays up.
 */
function Preview({ base, at }: { base: string; at: number }) {
  const step = Math.floor(at / PREVIEW_STEP) * PREVIEW_STEP
  const [wanted, setWanted] = useState(step)
  const [shown, setShown] = useState<number | null>(null)
  const [failed, setFailed] = useState(false)
  // Wait for the pointer to settle a little before asking the server.
  useEffect(() => {
    const t = setTimeout(() => setWanted(step), 60)
    return () => clearTimeout(t)
  }, [step])
  useEffect(() => {
    let alive = true
    const img = new Image()
    img.onload = () => alive && setShown(wanted)
    img.onerror = () => alive && setFailed(true)
    img.src = `${base}/preview/${wanted}`
    return () => {
      alive = false
    }
  }, [base, wanted])
  if (failed) return null
  return (
    <Squircle radius={10} edge className="block aspect-video w-44 bg-media-panel/90 shadow-lg">
      {shown !== null && <img src={`${base}/preview/${shown}`} alt="" className="size-full object-cover" />}
    </Squircle>
  )
}

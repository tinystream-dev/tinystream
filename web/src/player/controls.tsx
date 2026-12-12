// SPDX-License-Identifier: AGPL-3.0-or-later

import { ArrowLeft, Camera, Pause, Play, RotateCcw, RotateCw, Volume1, Volume2, VolumeX } from 'lucide-react'
import { type ReactNode, type RefObject, useEffect, useRef, useState } from 'react'
import { clock } from '@tinystream/shared/format'
import { Link } from '../components/Link'
import { Squircle } from '../components/Squircle'
import { Spinner, useTip } from '../components/ui'
import type { Chapter, Clip, Playback } from '../lib/api'
import type { SeriesGlimpse } from '../components/SeriesPanel'
import { airs, episodeCode } from '../lib/downloads'
import type { Frames, StreamEngine } from './engine'

/** What the video is and how its frames are doing, for telling playback problems apart. */
export function FrameCount({ engine, label }: { engine: RefObject<StreamEngine | null>; label: string | null }) {
  const [frames, setFrames] = useState<Frames | null>(null)
  useEffect(() => {
    const read = () => setFrames(engine.current?.stats() ?? null)
    read()
    const id = setInterval(read, 1000)
    return () => clearInterval(id)
  }, [engine])
  const counts = frames && [
    frames.shown === null ? `${frames.decoded} decoded` : `${frames.shown} shown`,
    `${frames.dropped} dropped`,
  ]
  return <p className="px-2.5 pb-2 text-2xs text-ink-3 tabular">{[label, ...(counts ?? [])].filter(Boolean).join(' · ')}</p>
}

export type Shot = { key: number; clip?: Clip; error?: string }

/**
 * A screenshot being taken: the picture flashes like a shutter, then what was
 * saved slides into the corner (toasts can't reach a full-screen player).
 */
export function ShotCard({ shot, onClose }: { shot: Shot; onClose: () => void }) {
  const { clip, error } = shot
  return (
    <>
      <div key={shot.key} className="pointer-events-none absolute inset-0 z-30 animate-[shutter_420ms_ease-out_forwards] bg-media-ink" />
      <div className="absolute right-5 bottom-28 z-40 w-56 animate-[rise_220ms_cubic-bezier(.2,.8,.2,1)] md:w-64">
        <Squircle radius={14} edge className="overflow-hidden bg-float shadow-[0_12px_32px_color-mix(in_srgb,var(--color-media-shade)_50%,transparent)]">
          {error ? (
            <div className="p-3">
              <p className="text-sm font-medium">Couldn’t take a screenshot</p>
              <p className="mt-0.5 line-clamp-3 text-xs text-ink-2">{error}</p>
            </div>
          ) : (
            <Link to="/clips" search={{ clip: clip?.id }} disabled={!clip} onClick={onClose} className="block outline-none">
              <div className="grid aspect-video place-items-center bg-media-shade">
                {clip?.poster ? <img src={clip.poster} alt="" className="size-full object-cover" /> : <Spinner className="size-5" />}
              </div>
              <p className="flex items-center gap-2 px-3 py-2 text-[13px] font-medium">
                <Camera className="size-3.5 text-highlight" />
                {clip ? 'Saved to Clips' : 'Taking a screenshot…'}
              </p>
            </Link>
          )}
        </Squircle>
      </div>
    </>
  )
}

/** A track list's heading; in a room, says when you've gone your own way. */
export function TrackHeading({ label, own, onFollow }: { label: string; own: boolean; onFollow: () => void }) {
  return (
    <p className="flex items-center justify-between gap-2 px-2.5 pt-1.5 pb-1 text-xs text-ink-3">
      {label}
      {own && (
        <button onClick={onFollow} className="text-ink-2 underline-offset-2 hover:text-ink hover:underline">
          Your own · follow the room
        </button>
      )}
    </p>
  )
}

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

/**
 * Light from the picture spilling into the black around it: a few pixels of
 * the frame, blown up and blurred. Each sample is blended over the last, so
 * a cut glows over rather than flashing.
 */
export function Ambilight({ video }: { video: RefObject<HTMLVideoElement | null> }) {
  const canvas = useRef<HTMLCanvasElement>(null)
  useEffect(() => {
    const v = video.current
    const ctx = canvas.current?.getContext('2d')
    if (!v || !ctx || matchMedia('(prefers-reduced-motion: reduce)').matches) return
    const { width, height } = ctx.canvas
    const id = setInterval(() => {
      if (v.readyState < 2 || document.hidden) return
      ctx.globalAlpha = v.paused ? 1 : 0.3
      try {
        ctx.drawImage(v, 0, 0, width, height)
      } catch {
        clearInterval(id)
      }
    }, 150)
    return () => clearInterval(id)
  }, [video])
  return (
    <canvas
      ref={canvas}
      width={32}
      height={18}
      aria-hidden
      className="pointer-events-none absolute inset-0 size-full scale-110 opacity-55 blur-[60px] saturate-150"
    />
  )
}

/** Paused for a while: what you're watching, big, over the receded frame. */
export function Resting({
  pb,
  line,
  overview,
  time,
  duration,
  shown,
}: {
  pb: Playback
  line: string | null
  overview: string | null
  time: number
  duration: number
  shown: boolean
}) {
  return (
    <div
      aria-hidden={!shown}
      className={`pointer-events-none absolute inset-0 flex items-center bg-linear-to-r from-media-shade/65 via-media-shade/25 to-transparent px-[7vw] transition-opacity duration-700 ${shown ? 'opacity-100' : 'opacity-0'}`}
    >
      <div
        className={`max-w-xl transition-[translate,filter] duration-[1200ms] ease-[cubic-bezier(.16,1,.3,1)] ${shown ? '' : 'translate-y-4 blur-md'}`}
      >
        <p className="text-xs font-medium tracking-[0.2em] text-media-ink/50 uppercase">Paused</p>
        <p className="mt-3 text-[40px] leading-[1.05] font-semibold tracking-[-0.025em] text-balance text-media-ink md:text-[52px]">
          {pb.title.name}
        </p>
        {line && <p className="mt-2.5 text-lg text-media-ink/75">{line}</p>}
        {overview && <p className="mt-4 line-clamp-4 text-[15px] leading-relaxed text-media-ink/60">{overview}</p>}
        {duration > 0 && (
          <p className="mt-6 text-sm text-media-ink/45 tabular">
            {clock(time)} of {clock(duration)}
          </p>
        )}
      </div>
    </div>
  )
}

/** Shown after the newest episode: you're caught up, and when the next one lands. */
export function Finale({ pb, series, onBack }: { pb: Playback; series: SeriesGlimpse | null; onBack?: () => void }) {
  const n = series?.next
  return (
    <div className="absolute inset-0 grid place-items-center bg-media-shade/60 p-6 backdrop-blur-sm animate-[fade_300ms_ease-out]">
      <div className="max-w-md text-center animate-[rise_400ms_cubic-bezier(.2,.8,.2,1)]">
        <p className="text-xs font-medium tracking-wide text-media-ink/60 uppercase">{n?.airAt ? 'You’re all caught up' : 'That’s the last one'}</p>
        <p className="mt-2 text-[30px] leading-tight font-semibold tracking-tight text-media-ink">{pb.title.name}</p>
        <p className="mt-2 text-[15px] text-media-ink/70">
          {n?.airAt
            ? `${episodeCode(n.season, n.episode)}${n.name ? ` “${n.name}”` : ''} airs ${airs(n.airAt).replace(/^(Today|Tomorrow)/, (w) => w.toLowerCase())}.`
            : series?.status === 'finished'
              ? 'You’ve finished the whole show.'
              : `You’ve watched every episode there is${pb.label ? `, up to ${pb.label}` : ''}.`}
        </p>
        {onBack && (
          <button
            onClick={onBack}
            className="mt-6 inline-flex h-11 items-center gap-2 rounded-[14px] bg-media-ink px-5 text-[15px] font-medium text-media-shade hover:bg-media-ink/90"
          >
            <ArrowLeft className="size-4.5" /> Back to the show
          </button>
        )}
      </div>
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

export function SkipPill({ children, shown, onClick }: { children: ReactNode; shown: boolean; onClick: () => void }) {
  return (
    <div
      className={`animate-[pop_160ms_ease-out] transition-opacity duration-500 ${shown ? 'opacity-100' : 'pointer-events-none opacity-0'}`}
    >
      <Squircle
        as="button"
        radius={12}
        edge
        onClick={onClick}
        className="flex h-9 items-center gap-2 bg-media-ink/10 px-3.5 text-[13px] font-medium text-media-ink/85 backdrop-blur-xl transition-colors hover:bg-media-ink/20 hover:text-media-ink"
      >
        {children}
        <span className="text-2xs text-media-ink/50">S</span>
      </Squircle>
    </div>
  )
}

export function UpNext({
  next,
  still,
  countdown,
  onPlay,
}: {
  next: NonNullable<Playback['next']>
  still: string
  countdown: number | null
  /** Missing when someone else decides. */
  onPlay?: () => void
}) {
  const body = (
    <>
      <div className="flex gap-3">
        <Squircle radius={9} className="aspect-video w-28 shrink-0 bg-panel">
          <img src={still} alt="" className="size-full object-cover" />
        </Squircle>
        <div className="min-w-0 flex-1 py-0.5">
          <p className="text-xs text-ink-3">Up next · {next.label}</p>
          <p className="mt-0.5 line-clamp-2 text-sm leading-snug font-medium">{next.name ?? next.label}</p>
        </div>
      </div>
      {onPlay && (
        <span
          className={`relative mt-2.5 flex h-9 w-full items-center justify-center gap-2 overflow-hidden rounded-[10px] text-sm font-medium text-on-accent transition-colors ${countdown !== null ? 'bg-accent/40' : 'bg-accent/85 group-hover:bg-accent-hover'}`}
        >
          {/* The countdown, as a fill sweeping across. */}
          {countdown !== null && <span className="absolute inset-0 origin-left animate-[sweep_5s_linear_forwards] bg-accent" />}
          <span className="relative flex items-center gap-2">
            <Play className="size-4 fill-current" />
            {countdown !== null ? 'Playing next' : 'Play now'}
          </span>
        </span>
      )}
    </>
  )
  return (
    <div className="lift animate-[pop_180ms_ease-out]">
      {onPlay ? (
        <Squircle
          as="button"
          radius={16}
          edge
          onClick={onPlay}
          className="group block w-80 bg-media-panel/85 p-2.5 text-left backdrop-blur-xl transition-colors hover:bg-media-panel"
        >
          {body}
        </Squircle>
      ) : (
        <Squircle radius={16} edge className="w-80 bg-media-panel/85 p-2.5 backdrop-blur-xl">
          {body}
        </Squircle>
      )}
    </div>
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

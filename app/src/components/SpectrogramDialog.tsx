import { useQuery } from '@tanstack/react-query'
import { useEffect, useMemo, useRef, useState } from 'react'
import { formatDuration, formatQuality, plural } from '../format'
import { onCoreEvent } from '../ipc/events'
import type { Track } from '../ipc/library'
import {
  BINS,
  FLOOR_DB,
  spectrogramCancel,
  spectrogramGet,
  type Spectrogram,
} from '../ipc/spectrogram'
import { toAppError } from '../ipc/errors'
import { useUiStore, type SpectrogramView } from '../stores/ui'
import { useSettings } from '../useSettings'
import { cn } from './cn'
import { Modal } from './Modal'
import { NORMAL_STOPS, palette, pixels, themeStops, type Stops } from './spectrogramColors'

const VIEWS: { id: SpectrogramView; label: string }[] = [
  { id: 'normal', label: 'Normal' },
  { id: 'theme', label: 'Theme' },
]

/** Numbers each analysis, so that only the one meant is cancelled. */
let requests = 0

/** Evenly spaced marks from 0 to `end`, at a round step. */
function marks(end: number, steps: number[], most: number) {
  const step = steps.find((candidate) => end / candidate <= most) ?? steps[steps.length - 1]
  return Array.from({ length: Math.floor(end / step) + 1 }, (_, i) => i * step)
}

const gradient = (stops: Stops) =>
  `linear-gradient(to top, ${stops
    .map(([at, [r, g, b]]) => `rgb(${r} ${g} ${b}) ${at * 100}%`)
    .join(', ')})`

function Canvas({ picture, stops }: { picture: Spectrogram; stops: Stops }) {
  const ref = useRef<HTMLCanvasElement>(null)
  useEffect(() => {
    const context = ref.current?.getContext('2d')
    if (!context) return
    const image = context.createImageData(picture.columns, BINS)
    image.data.set(pixels(picture, palette(stops)))
    context.putImageData(image, 0, 0)
  }, [picture, stops])
  return (
    <canvas
      ref={ref}
      width={picture.columns}
      height={BINS}
      role="img"
      aria-label="Spectrogram"
      className="absolute inset-0 size-full"
    />
  )
}

/** The picture with its time, frequency and level scales. */
function Plot({ picture, view }: { picture: Spectrogram; view: SpectrogramView }) {
  // A skin changes the colours of the theme view.
  const skin = useSettings().data?.['ui.skin']
  const stops = useMemo(
    () =>
      view === 'normal' || !skin
        ? NORMAL_STOPS
        : themeStops(getComputedStyle(document.documentElement)),
    [view, skin],
  )
  const top = picture.sampleRate / 2
  const seconds = picture.durationMs / 1000
  const tick = 'absolute whitespace-nowrap'
  return (
    <div className="grid grid-cols-[3.5rem_1fr_0.75rem_3.5rem] grid-rows-[20rem_1.25rem] gap-x-2 text-xs tabular-nums">
      <div aria-hidden className="relative">
        {marks(top, [1000, 2000, 5000, 10_000, 20_000, 50_000], 6).map((hz) => (
          <span
            key={hz}
            className={cn(tick, 'right-0 translate-y-1/2')}
            style={{ bottom: `${(hz / top) * 100}%` }}
          >
            {hz / 1000} kHz
          </span>
        ))}
      </div>
      <div className="relative">
        <Canvas picture={picture} stops={stops} />
      </div>
      <div aria-hidden style={{ background: gradient(stops) }} />
      <div aria-hidden className="relative">
        {marks(-FLOOR_DB, [20], 6).map((below) => (
          <span
            key={below}
            className={cn(tick, 'left-0 -translate-y-1/2')}
            style={{ top: `${(below / -FLOOR_DB) * 100}%` }}
          >
            {below === 0 ? 0 : -below} dB
          </span>
        ))}
      </div>
      <div aria-hidden className="relative col-start-2">
        {marks(seconds, [1, 2, 5, 10, 20, 30, 60, 120, 300, 600, 1800, 3600], 10).map((at) => (
          <span
            key={at}
            className={cn(tick, at > 0 && '-translate-x-1/2')}
            style={{ left: `${seconds ? (at / seconds) * 100 : 0}%` }}
          >
            {formatDuration(at * 1000)}
          </span>
        ))}
      </div>
    </div>
  )
}

/** A segmented switch between the two looks. */
function ViewSwitch() {
  const view = useUiStore((state) => state.spectrogramView)
  const setView = useUiStore((state) => state.setSpectrogramView)
  return (
    <div role="radiogroup" aria-label="View" className="bg-elevated rounded-pill flex p-0.5">
      {VIEWS.map(({ id, label }) => (
        <button
          key={id}
          type="button"
          role="radio"
          aria-checked={view === id}
          onClick={() => setView(id)}
          className={cn(
            'rounded-pill px-3 py-1 text-xs font-semibold transition-colors',
            view === id ? 'bg-panel text-fg shadow' : 'text-muted hover:text-fg',
          )}
        >
          {label}
        </button>
      ))}
    </div>
  )
}

function Analysis({ track }: { track: Track }) {
  const view = useUiStore((state) => state.spectrogramView)
  const [progress, setProgress] = useState(0)
  const [request] = useState(() => ++requests)
  const { data, error } = useQuery({
    queryKey: ['spectrogram', track.id, request],
    queryFn: () => spectrogramGet(track.id, request),
    // Megabytes of levels are not worth keeping once the dialog is closed.
    gcTime: 0,
    staleTime: Infinity,
    retry: false,
  })
  const done = data !== undefined || error !== null

  useEffect(() => {
    const subscription = onCoreEvent('spectrogram:progress', ({ trackId, fraction }) => {
      if (trackId === track.id) setProgress(fraction)
    })
    return () => void subscription.then((unlisten) => unlisten())
  }, [track.id])
  // Closing the dialog stops the work.
  const finished = useRef(done)
  useEffect(() => {
    finished.current = done
  }, [done])
  const open = useRef(false)
  useEffect(() => {
    open.current = true
    return () => {
      open.current = false
      // A development build runs effects twice: it is closed only if the
      // second run has not come by the time this one's caller is done.
      queueMicrotask(() => {
        if (!open.current && !finished.current) void spectrogramCancel(request)
      })
    }
  }, [request])

  const details = data && [
    formatQuality(track),
    `${data.sampleRate.toLocaleString()} Hz`,
    plural(data.channels, 'channel'),
    `window ${(BINS - 1) * 2}, Hann`,
  ]

  return (
    <>
      {data ? (
        <figure className={cn('rounded-md p-3', view === 'normal' && 'bg-black text-white')}>
          <figcaption className="mb-3 text-xs">{details?.filter(Boolean).join(' · ')}</figcaption>
          <Plot picture={data} view={view} />
        </figure>
      ) : error ? (
        <p role="alert" className="text-danger">
          {toAppError(error).message}
        </p>
      ) : (
        <div className="flex h-80 flex-col items-center justify-center gap-3">
          <p className="text-muted text-sm">Analysing…</p>
          <progress
            aria-label="Analysing"
            value={progress}
            className="accent-accent w-64 max-w-full"
          />
        </div>
      )}
    </>
  )
}

export function SpectrogramDialog() {
  const track = useUiStore((state) => state.spectrogramTrack)
  const setTrack = useUiStore((state) => state.setSpectrogramTrack)
  return (
    <Modal
      open={track !== null}
      onOpenChange={(open) => !open && setTrack(null)}
      title={track ? `Spectrogram of ${track.title}` : 'Spectrogram'}
      actions={<ViewSwitch />}
      className="w-[calc(100%-2rem)] max-w-5xl"
    >
      {track && <Analysis key={track.id} track={track} />}
    </Modal>
  )
}

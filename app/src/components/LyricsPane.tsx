import { useEffect, useRef } from 'react'
import { toAppError } from '../ipc/errors'
import { seek } from '../ipc/player'
import type { LyricLine } from '../ipc/playlists'
import { run } from '../run'
import { usePlayerStore } from '../stores/player'
import { useLyrics } from '../usePlaylists'
import { currentLine } from './lyrics'

function SyncedLyrics({ lines }: { lines: LyricLine[] }) {
  const positionMs = usePlayerStore((state) => state.positionMs)
  const current = currentLine(lines, positionMs)
  const list = useRef<HTMLOListElement>(null)

  // Keeps the line being sung in the middle of the pane, without moving the page.
  useEffect(() => {
    const pane = list.current?.parentElement
    const line = list.current?.children[current] as HTMLElement | undefined
    if (!pane || !line) return
    const top = line.offsetTop - pane.clientHeight / 2 + line.clientHeight / 2
    void pane.scrollTo?.({ top, behavior: 'smooth' })
  }, [current])

  return (
    <div className="mt-2 max-h-72 overflow-y-auto">
      <ol ref={list} className="flex flex-col gap-1">
        {lines.map((line, index) => (
          <li key={`${line.timeMs}-${index}`}>
            <button
              type="button"
              aria-current={index === current ? 'true' : undefined}
              onClick={() => {
                usePlayerStore.setState({ positionMs: line.timeMs })
                run(seek(line.timeMs))
              }}
              className="text-muted hover:text-fg aria-[current=true]:text-fg w-full rounded-sm px-1 py-0.5 text-left text-base aria-[current=true]:font-bold"
            >
              {line.text || '♪'}
            </button>
          </li>
        ))}
      </ol>
    </div>
  )
}

/** The lyrics of a track, following playback when they are timed. */
export function LyricsPane({ trackId }: { trackId: string }) {
  const { data, error } = useLyrics(trackId)
  let body
  if (error) {
    body = <p className="text-muted text-sm">{toAppError(error).message}</p>
  } else if (!data) {
    body = (
      <p role="status" className="text-muted text-sm">
        Loading…
      </p>
    )
  } else if (data.kind === 'synced') {
    body = <SyncedLyrics lines={data.lines} />
  } else if (data.kind === 'static') {
    body = (
      // Focusable, so the keyboard can scroll it.
      <p tabIndex={0} className="mt-2 max-h-72 overflow-y-auto text-sm whitespace-pre-wrap">
        {data.text}
      </p>
    )
  } else {
    body = <p className="text-muted text-sm">Lyrics not available</p>
  }
  return (
    <section aria-label="Lyrics" className="bg-elevated rounded-md p-4">
      <h3 className="font-bold">Lyrics</h3>
      {body}
    </section>
  )
}

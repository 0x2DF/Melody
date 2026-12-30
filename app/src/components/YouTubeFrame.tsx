import { useEffect, useRef } from 'react'
import { onCoreEvent } from '../ipc/events'
import { pause } from '../ipc/player'
import { run } from '../run'
import { usePlayerStore } from '../stores/player'
import { useUiStore } from '../stores/ui'

const ORIGIN = 'https://www.youtube.com'
const ENDED = 0
const PLAYING = 1

/** What YouTube's player says, as far as it is used here. */
function read(data: unknown): { event?: string; info?: unknown } {
  if (typeof data !== 'string') return {}
  try {
    const message: unknown = JSON.parse(data)
    return typeof message === 'object' && message !== null ? message : {}
  } catch {
    return {}
  }
}

function stateOf({ event, info }: ReturnType<typeof read>): unknown {
  if (event === 'onStateChange') return info
  const delivery = event === 'infoDelivery' || event === 'initialDelivery'
  if (delivery && typeof info === 'object' && info !== null && 'playerState' in info) {
    return info.playerState
  }
}

/**
 * YouTube's own player in a frame. No script of YouTube's runs in this page: the
 * two talk through messages. It and Melody's player never sound together, and it
 * stops whenever it cannot be seen. Give it a key, as a frame plays one video.
 */
export function YouTubeFrame({
  videoId,
  title,
  onPlaying,
  onEnded,
  onFailed,
}: {
  videoId: string
  title: string
  onPlaying: () => void
  onEnded: () => void
  /** The video cannot be played here. */
  onFailed: () => void
}) {
  const frame = useRef<HTMLIFrameElement>(null)
  const handlers = useRef({ onPlaying, onEnded, onFailed })
  useEffect(() => {
    handlers.current = { onPlaying, onEnded, onFailed }
  })

  useEffect(() => {
    const send = (message: object) =>
      frame.current?.contentWindow?.postMessage(
        JSON.stringify({ id: 1, channel: 'widget', ...message }),
        ORIGIN,
      )
    const command = (func: string, ...args: string[]) => send({ event: 'command', func, args })
    const stop = () => command('pauseVideo')

    let state: unknown
    // The player answers once it has loaded, however long that takes.
    const greeting = setInterval(() => send({ event: 'listening' }), 250)
    const listen = (event: MessageEvent) => {
      if (event.origin !== ORIGIN || event.source !== frame.current?.contentWindow) return
      const message = read(event.data)
      if (message.event === 'onReady' || message.event === 'initialDelivery') {
        clearInterval(greeting)
        command('addEventListener', 'onStateChange')
        command('addEventListener', 'onError')
      }
      if (message.event === 'onError') handlers.current.onFailed()
      const next = stateOf(message)
      if (next === undefined || next === state) return
      state = next
      if (state === PLAYING) {
        if (usePlayerStore.getState().player?.status === 'playing') run(pause())
        handlers.current.onPlaying()
      }
      if (state === ENDED) handlers.current.onEnded()
    }
    window.addEventListener('message', listen)

    const hidden = () => document.hidden && stop()
    document.addEventListener('visibilitychange', hidden)
    const minimized = onCoreEvent('window:minimized', stop)
    const unsubscribe = [
      usePlayerStore.subscribe(({ player }, before) => {
        if (player?.status === 'playing' && before.player?.status !== 'playing') stop()
      }),
      // The Detailed Track View covers this one.
      useUiStore.subscribe(({ detailsOpen }) => detailsOpen && stop()),
    ]
    return () => {
      clearInterval(greeting)
      window.removeEventListener('message', listen)
      document.removeEventListener('visibilitychange', hidden)
      void minimized.then((unlisten) => unlisten())
      unsubscribe.forEach((end) => end())
    }
  }, [])

  const options = new URLSearchParams({
    autoplay: '1',
    enablejsapi: '1',
    playsinline: '1',
    rel: '0',
    origin: window.location.origin,
  })
  return (
    <iframe
      ref={frame}
      title={`YouTube video: ${title}`}
      src={`${ORIGIN}/embed/${videoId}?${options}`}
      allow="autoplay; encrypted-media; fullscreen"
      // YouTube refuses to play for a page that does not say what it is.
      referrerPolicy="strict-origin-when-cross-origin"
      className="size-full border-0"
    />
  )
}

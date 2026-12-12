import { useEffect, useRef } from 'react'
import { IoChevronDown, IoList } from 'react-icons/io5'
import { Link } from 'react-router'
import type { PlayerState, QueueItem } from '../ipc/player'
import { useUiStore } from '../stores/ui'
import { Artwork } from './Artwork'
import { AddToPlaylistButton } from './AddToPlaylist'
import { AvailabilityIndicator } from './AvailabilityIndicator'
import { Box } from './Box'
import { IconButton } from './IconButton'
import { LikeButton } from './LikeButton'
import { LyricsPane } from './LyricsPane'
import { SeekBar, TransportControls, VolumeControl } from './PlayerControls'
import { sourceName } from './source'

const pane = 'bg-elevated rounded-md p-4'

/** The Detailed Track View, laid over the main view. */
export function NowPlaying({ player, current }: { player: PlayerState; current: QueueItem }) {
  const { setDetailsOpen, setQueueOpen } = useUiStore()
  const { track } = current
  const back = useRef<HTMLButtonElement>(null)
  const link = 'hover:text-fg hover:underline'
  const action = 'text-muted hover:text-fg rounded-full px-3 py-2 text-sm font-bold'

  useEffect(() => {
    const opener = document.activeElement
    back.current?.focus()
    return () => {
      // Back to where the listener was, unless they have moved on.
      if (document.activeElement === document.body && opener instanceof HTMLElement) {
        opener.focus()
      }
    }
  }, [])
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !event.defaultPrevented) setDetailsOpen(false)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [setDetailsOpen])

  return (
    <Box
      role="region"
      aria-label="Now playing"
      className="absolute inset-0 z-10 overflow-y-auto p-6"
    >
      <IconButton
        ref={back}
        label="Back"
        icon={IoChevronDown}
        size={24}
        onClick={() => setDetailsOpen(false)}
      />
      <div className="mx-auto flex max-w-xl flex-col items-center gap-4 text-center">
        <Artwork id={track.artworkId} size={640} className="w-full max-w-[min(24rem,40vh)]" />
        <div className="w-full min-w-0">
          <h2 className="text-2xl font-bold break-words">{track.title}</h2>
          <p className="text-muted break-words">
            <Link to={`/artist/${track.artistId}`} className={link}>
              {track.artist}
            </Link>
            {track.album && (
              <>
                {' · '}
                <Link to={`/album/${track.albumId}`} className={link}>
                  {track.album}
                </Link>
              </>
            )}
          </p>
          <p className="text-muted mt-1 flex items-center justify-center gap-2 text-xs">
            {sourceName(track.origin)}
            <AvailabilityIndicator availability={track.availability} />
          </p>
        </div>
        <div className="w-full">
          <SeekBar />
          <TransportControls player={player} />
        </div>
        <VolumeControl player={player} />
        <div className="flex flex-wrap items-center justify-center gap-2">
          <LikeButton track={track} />
          <AddToPlaylistButton
            scope={{ kind: 'tracks', ids: [track.id] }}
            disabled={!track.albumId}
          />
          <IconButton label="Open queue" icon={IoList} onClick={() => setQueueOpen(true)} />
          <Link to={`/album/${track.albumId}`} className={action}>
            Go to album
          </Link>
          <Link to={`/artist/${track.artistId}`} className={action}>
            Go to artist
          </Link>
        </div>
      </div>
      <div className="mx-auto mt-6 grid max-w-3xl gap-4 sm:grid-cols-2">
        <LyricsPane trackId={track.id} />
        <section aria-label="Similar music" className={pane}>
          <h3 className="font-bold">Similar music</h3>
          <p className="text-muted text-sm">Recommendations are not available yet.</p>
        </section>
      </div>
    </Box>
  )
}

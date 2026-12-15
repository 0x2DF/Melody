import { useCallback, useEffect } from 'react'
import { TbArrowsDiagonal } from 'react-icons/tb'
import { useSkin } from '../hooks/useSkin'
import { onCoreEvent } from '../ipc/events'
import { playerGet, queueGet } from '../ipc/player'
import { miniPlayerClose } from '../ipc/window'
import { showError } from '../notify'
import { run } from '../run'
import { setPlayer, usePlayerStore } from '../stores/player'
import { useQueueStore } from '../stores/queue'
import { Artwork } from './Artwork'
import { Box } from './Box'
import { IconButton } from './IconButton'
import { SeekBar, TransportControls, VolumeControl } from './PlayerControls'
import { Toasts } from './Toasts'

/** Keeps the player and the queue current. Everything else is the main window's. */
function useMiniEvents() {
  const loadQueue = useCallback(() => {
    run(queueGet().then((queue) => useQueueStore.setState({ queue })))
  }, [])
  useEffect(() => {
    const loadPlayer = () => run(playerGet().then(setPlayer))
    const subscriptions = [
      onCoreEvent('player:state', setPlayer),
      onCoreEvent('player:position', ({ positionMs, durationMs }) =>
        usePlayerStore.setState({ positionMs, durationMs }),
      ),
      onCoreEvent('player:error', showError),
      onCoreEvent('queue:changed', loadQueue),
      // Tracks may have come or gone.
      onCoreEvent('library:changed', () => {
        loadPlayer()
        loadQueue()
      }),
    ]
    loadPlayer()
    loadQueue()
    return () => {
      for (const subscription of subscriptions) void subscription.then((unlisten) => unlisten())
    }
  }, [loadQueue])
}

/**
 * The mini player (SDS §4.8): the window's whole page. It is small and sits
 * above other windows, with what is playing, what comes next, and the controls.
 */
export function MiniPlayer() {
  useMiniEvents()
  useSkin()
  const player = usePlayerStore((state) => state.player)
  const queue = useQueueStore((state) => state.queue)
  const track = player?.current?.track
  const upNext = queue?.entries[queue.currentIndex + 1]?.track

  return (
    <div className="h-full p-2">
      <Box
        role="region"
        aria-label="Mini player"
        data-tauri-drag-region
        className="flex h-full flex-col justify-between gap-2 p-3 select-none"
      >
        <div data-tauri-drag-region className="flex items-center gap-3">
          <Artwork id={track?.artworkId} size={64} className="size-14" />
          <div data-tauri-drag-region className="min-w-0 flex-1">
            <p data-tauri-drag-region className="truncate text-sm font-semibold">
              {track?.title ?? 'Nothing playing'}
            </p>
            <p data-tauri-drag-region className="text-muted truncate text-xs">
              {track?.artist ?? 'Play something in Melody'}
            </p>
          </div>
          <IconButton
            label="Back to Melody"
            icon={TbArrowsDiagonal}
            onClick={() => run(miniPlayerClose())}
          />
        </div>
        {player && track ? (
          <>
            <SeekBar />
            <div className="flex items-center justify-between">
              <TransportControls player={player} />
              <VolumeControl player={player} />
            </div>
            <p aria-label="Up next" className="text-muted truncate text-xs">
              {upNext ? `Up next: ${upNext.title} · ${upNext.artist}` : 'Nothing queued after this'}
            </p>
          </>
        ) : (
          <div />
        )}
      </Box>
      <Toasts />
    </div>
  )
}

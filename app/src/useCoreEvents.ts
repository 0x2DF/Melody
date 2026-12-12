import { useQueryClient } from '@tanstack/react-query'
import { useEffect } from 'react'
import { onCoreEvent } from './ipc/events'
import { playerGet } from './ipc/player'
import { showError } from './notify'
import { run } from './run'
import { setPlayer, usePlayerStore } from './stores/player'
import { useScanStore } from './stores/scan'

/** Keeps cached queries and mirrors in step with changes the core announces. */
export function useCoreEvents() {
  const client = useQueryClient()
  useEffect(() => {
    const invalidate = (...keys: string[]) =>
      keys.forEach((key) => void client.invalidateQueries({ queryKey: [key] }))
    const loadPlayer = () => run(playerGet().then(setPlayer))
    const subscriptions = [
      onCoreEvent('player:state', setPlayer),
      onCoreEvent('player:position', ({ positionMs, durationMs }) =>
        usePlayerStore.setState({ positionMs, durationMs }),
      ),
      onCoreEvent('player:error', showError),
      onCoreEvent('settings:changed', (settings) => client.setQueryData(['settings'], settings)),
      onCoreEvent('scan:progress', (progress) => useScanStore.setState({ progress })),
      onCoreEvent('scan:finished', () => {
        useScanStore.setState({ progress: null })
        invalidate('folders', 'scan-report')
      }),
      onCoreEvent('playlists:changed', () => invalidate('playlists')),
      // Recent plays and 100 Most Played both come from the history.
      onCoreEvent('history:changed', () => invalidate('history', 'playlists')),
      onCoreEvent('library:changed', () => {
        // Playlist entries and lyrics are found through the library.
        invalidate('library', 'search', 'folders', 'playlists', 'lyrics', 'history')
        // The current track may have become available or unavailable.
        loadPlayer()
      }),
    ]
    loadPlayer()
    return () => {
      for (const subscription of subscriptions) void subscription.then((unlisten) => unlisten())
    }
  }, [client])
}

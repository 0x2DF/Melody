import { useQueryClient } from '@tanstack/react-query'
import { useEffect } from 'react'
import { authState, type AuthState } from './ipc/auth'
import { dataLocation, MOVE_FAILED } from './ipc/data'
import { onCoreEvent } from './ipc/events'
import { playerGet } from './ipc/player'
import { showError } from './notify'
import { run } from './run'
import { setPlayer, usePlayerStore } from './stores/player'
import { useScanStore } from './stores/scan'
import { addAnswer } from './stores/search'
import { setAuth, useSessionStore } from './stores/session'
import { useUiStore } from './stores/ui'

/** Prompts for a new sign-in when the backend has ended the session. */
function takeAuth(auth: AuthState) {
  const ended = auth.sessionEnded && !useSessionStore.getState().auth?.sessionEnded
  setAuth(auth)
  if (ended) useUiStore.getState().setSignInOpen(true)
}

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
      onCoreEvent('auth:changed', takeAuth),
      onCoreEvent('auth:error', showError),
      onCoreEvent('settings:changed', (settings) => client.setQueryData(['settings'], settings)),
      onCoreEvent('scan:progress', (progress) => useScanStore.setState({ progress })),
      onCoreEvent('scan:finished', () => {
        useScanStore.setState({ progress: null })
        invalidate('folders', 'scan-report')
      }),
      onCoreEvent('playlists:changed', () => invalidate('playlists')),
      onCoreEvent('sources:status', () => {
        invalidate('sources', 'library', 'search', 'playlists', 'history')
        invalidate('presets', 'explore', 'source-albums')
        // The current track may belong to a source that came or went.
        loadPlayer()
      }),
      // Which tracks are cached shows wherever tracks are listed.
      onCoreEvent('cache:changed', () =>
        invalidate('cache', 'library', 'search', 'playlists', 'history', 'explore'),
      ),
      onCoreEvent('cache:error', showError),
      onCoreEvent('search:remote_results', addAnswer),
      onCoreEvent('explore:changed', () => invalidate('explore')),
      onCoreEvent('discoveries:changed', () => invalidate('discoveries')),
      // Recent plays and 100 Most Played both come from the history.
      onCoreEvent('history:changed', () => invalidate('history', 'playlists')),
      onCoreEvent('library:changed', () => {
        // Playlist entries and lyrics are found through the library.
        invalidate('library', 'search', 'folders', 'playlists', 'lyrics', 'history')
        invalidate('explore', 'source-albums')
        // The current track may have become available or unavailable.
        loadPlayer()
      }),
    ]
    loadPlayer()
    run(authState().then(takeAuth))
    run(
      dataLocation().then(({ notice }) => {
        if (notice === 'moveFailed') showError(MOVE_FAILED)
      }),
    )
    return () => {
      for (const subscription of subscriptions) void subscription.then((unlisten) => unlisten())
    }
  }, [client])
}

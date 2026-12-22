import { useQuery } from '@tanstack/react-query'
import type { PlayScope } from './ipc/player'
import { FAVORITES, lyricsGet, playlistGet, playlistMatches, playlistsList } from './ipc/playlists'

// The core's `playlists:changed` and `library:changed` invalidate these.
export const usePlaylists = () => useQuery({ queryKey: ['playlists'], queryFn: playlistsList })

export const usePlaylist = (id: string) =>
  useQuery({ queryKey: ['playlists', id], queryFn: () => playlistGet(id) })

export const usePlaylistMatches = (scope: PlayScope) =>
  useQuery({ queryKey: ['playlists', 'matches', scope], queryFn: () => playlistMatches(scope) })

/** The ids of the tracks in Favorites, as the library knows them now. */
export const useFavoriteIds = () =>
  useQuery({
    queryKey: ['playlists', FAVORITES],
    queryFn: () => playlistGet(FAVORITES),
    select: (detail) => new Set(detail.items.map((item) => item.track.id)),
  })

export const useLyrics = (trackId: string) =>
  useQuery({ queryKey: ['lyrics', trackId], queryFn: () => lyricsGet(trackId) })

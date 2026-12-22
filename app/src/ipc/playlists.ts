import type { Lyrics } from './generated/Lyrics'
import type { Playlist } from './generated/Playlist'
import type { PlaylistDetail } from './generated/PlaylistDetail'
import type { PlaylistExport } from './generated/PlaylistExport'
import type { PlaylistFormat } from './generated/PlaylistFormat'
import type { PlaylistImport } from './generated/PlaylistImport'
import type { PlaylistMatches } from './generated/PlaylistMatches'
import type { PlayScope } from './generated/PlayScope'
import { transport } from './transport'

export type { AddedBy } from './generated/AddedBy'
export type { LyricLine } from './generated/LyricLine'
export type { PlaylistItem } from './generated/PlaylistItem'
export type { PlaylistKind } from './generated/PlaylistKind'
export type { Lyrics, Playlist, PlaylistDetail, PlaylistExport, PlaylistFormat, PlaylistImport }

export const FAVORITES = 'favorites'
/** The most entries a playlist holds. */
export const MAX_PLAYLIST_ENTRIES = 2048

const invoke = <T = void>(command: string, args?: Record<string, unknown>) =>
  transport().invoke<T>(command, args)

/** Favorites, 100 Most Played, then the user's playlists by name. */
export const playlistsList = () => invoke<Playlist[]>('playlists_list')
export const playlistGet = (id: string) => invoke<PlaylistDetail>('playlist_get', { id })
export const playlistCreate = (name: string, description?: string) =>
  invoke<Playlist>('playlist_create', { name, description })
/** An empty description removes it. */
export const playlistUpdate = (id: string, changes: { name?: string; description?: string }) =>
  invoke<Playlist>('playlist_update', { id, ...changes })
export const playlistDelete = (id: string) => invoke('playlist_delete', { id })
/** Resolves with how many tracks were added, leaving out held ones if asked. */
export const playlistAdd = (id: string, scope: PlayScope, skipHeld = false) =>
  invoke<number>('playlist_add', { id, scope, skipHeld })
/** Which of the user's playlists already hold any of the tracks. */
export const playlistMatches = (scope: PlayScope) =>
  invoke<PlaylistMatches>('playlist_matches', { scope })
export const playlistRemove = (id: string, entryIds: string[]) =>
  invoke('playlist_remove', { id, entryIds })
export const playlistMove = (id: string, entryId: string, toIndex: number) =>
  invoke('playlist_move', { id, entryId, toIndex })
/** Opens the system save dialog. `null` when the user cancels. */
export const playlistExport = (id: string, format: PlaylistFormat) =>
  invoke<PlaylistExport | null>('playlist_export', { id, format })
/** Opens the system file dialog. `null` when the user cancels. */
export const playlistImport = () => invoke<PlaylistImport | null>('playlist_import')
/** Resolves with whether the track is a favorite now. */
export const favoriteToggle = (trackId: string) => invoke<boolean>('favorite_toggle', { trackId })
export const queueSaveAsPlaylist = (name: string) =>
  invoke<Playlist>('queue_save_as_playlist', { name })

export const lyricsGet = (trackId: string) => invoke<Lyrics>('lyrics_get', { trackId })

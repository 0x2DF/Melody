import type { ExploreTracks } from './generated/ExploreTracks'
import type { RemoteResults } from './generated/RemoteResults'
import type { RemoteSource } from './generated/RemoteSource'
import type { Album, Track } from './library'
import type { Source } from './sources'
import { transport } from './transport'

export type { ExploreTracks, RemoteResults, RemoteSource }

/** The preset sources an administrator lists, in their order. */
export const presetsList = () => transport().invoke<Source[]>('presets_list')
export const presetToggle = (id: string, enabled: boolean) =>
  transport().invoke<void>('preset_toggle', { id, enabled })

/** `sourceId` narrows each of these to one source. */
export const exploreNew = (sourceId?: string) =>
  transport().invoke<Track[]>('explore_new', { sourceId })
export const explorePopular = (sourceId: string) =>
  transport().invoke<ExploreTracks>('explore_popular', { sourceId })
export const exploreGenres = (sourceId?: string) =>
  transport().invoke<string[]>('explore_genres', { sourceId })
export const exploreGenre = (genre: string, sourceId?: string) =>
  transport().invoke<ExploreTracks>('explore_genre', { genre, sourceId })
export const sourcesRecentAlbums = () => transport().invoke<Album[]>('sources_recent_albums')

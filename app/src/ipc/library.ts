import type { Album } from './generated/Album'
import type { AlbumQuery } from './generated/AlbumQuery'
import type { Artist } from './generated/Artist'
import type { FolderListing } from './generated/FolderListing'
import type { ScanFolder } from './generated/ScanFolder'
import type { ScanReportEntry } from './generated/ScanReportEntry'
import type { SearchResults } from './generated/SearchResults'
import type { SearchScope } from './generated/SearchScope'
import type { Track } from './generated/Track'
import type { TrackPage } from './generated/TrackPage'
import type { TrackQuery } from './generated/TrackQuery'
import { transport } from './transport'

export type { ScanProgress } from './generated/ScanProgress'
export type { ScanSummary } from './generated/ScanSummary'
export type { SearchScope }
export type { TrackSort } from './generated/TrackSort'
export type {
  Album,
  AlbumQuery,
  Artist,
  FolderListing,
  ScanFolder,
  ScanReportEntry,
  SearchResults,
  Track,
  TrackPage,
  TrackQuery,
}

export const foldersList = () => transport().invoke<ScanFolder[]>('folders_list')
/** Opens the system folder picker. `null` when the user cancels. */
export const foldersAdd = () => transport().invoke<ScanFolder | null>('folders_add')
export const foldersRemove = (id: string) => transport().invoke<void>('folders_remove', { id })
export const scanStart = () => transport().invoke<void>('scan_start')
export const scanReport = () => transport().invoke<ScanReportEntry[]>('scan_report')

export const libraryTracks = (query: TrackQuery) =>
  transport().invoke<TrackPage>('library_tracks', { query })
export const libraryAlbums = (query: AlbumQuery = {}) =>
  transport().invoke<Album[]>('library_albums', { query })
export const libraryArtists = () => transport().invoke<Artist[]>('library_artists')
export const libraryRecentAlbums = () => transport().invoke<Album[]>('library_recent_albums')
/** The tracks played most recently, newest first. */
export const historyRecent = () => transport().invoke<Track[]>('history_recent')
export const libraryFolder = (folderId: string, path: string) =>
  transport().invoke<FolderListing>('library_folder', { folderId, path })
export const trackGet = (id: string) => transport().invoke<Track>('track_get', { id })
/** Shows the file that holds a track in the system's file manager. */
export const trackReveal = (id: string) => transport().invoke('track_reveal', { id })

export const search = (query: string, scopes: SearchScope[] = ['library']) =>
  transport().invoke<SearchResults>('search', { query, scopes })

export type ArtworkSize = 64 | 300 | 640

/** Where the WebView loads a thumbnail from. Images do not cross IPC. */
export const artworkUrl = (id: string, size: ArtworkSize) =>
  transport().fileSrc(`${id}-${size}`, 'melodyimg')

import { useMutation, useQuery } from '@tanstack/react-query'
import {
  foldersAdd,
  foldersList,
  foldersRemove,
  historyRecent,
  libraryAlbums,
  libraryArtists,
  libraryFolder,
  libraryRecentAlbums,
  scanStart,
  type AlbumQuery,
} from './ipc/library'
import { showError } from './notify'

// Every library query is invalidated by the core's `library:changed`.
export const useFolders = () => useQuery({ queryKey: ['folders'], queryFn: foldersList })

export const useAlbums = (query: AlbumQuery = {}) =>
  useQuery({ queryKey: ['library', 'albums', query], queryFn: () => libraryAlbums(query) })

export const useArtists = () =>
  useQuery({ queryKey: ['library', 'artists'], queryFn: libraryArtists })

export const useFolderListing = (folderId: string, path: string, enabled = true) =>
  useQuery({
    queryKey: ['library', 'folder', folderId, path],
    queryFn: () => libraryFolder(folderId, path),
    enabled,
  })

export const useRecentAlbums = () =>
  useQuery({ queryKey: ['library', 'recent-albums'], queryFn: libraryRecentAlbums })

export const useRecentPlays = () => useQuery({ queryKey: ['history'], queryFn: historyRecent })

export const useAddFolder = () => useMutation({ mutationFn: foldersAdd, onError: showError })
export const useRemoveFolder = () => useMutation({ mutationFn: foldersRemove, onError: showError })
export const useRescan = () => useMutation({ mutationFn: scanStart, onError: showError })

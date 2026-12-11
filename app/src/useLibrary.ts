import { useMutation, useQuery } from '@tanstack/react-query'
import toast from 'react-hot-toast'
import { toAppError } from './ipc/errors'
import {
  foldersAdd,
  foldersList,
  foldersRemove,
  libraryAlbums,
  libraryArtists,
  libraryFolder,
  scanStart,
  type AlbumQuery,
} from './ipc/library'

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

const onError = (error: unknown) => toast.error(toAppError(error).message)

export const useAddFolder = () => useMutation({ mutationFn: foldersAdd, onError })
export const useRemoveFolder = () => useMutation({ mutationFn: foldersRemove, onError })
export const useRescan = () => useMutation({ mutationFn: scanStart, onError })

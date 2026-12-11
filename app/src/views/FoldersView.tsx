import { useState } from 'react'
import { Link } from 'react-router'
import { Button } from '../components/Button'
import { FolderNode, type Directory } from '../components/FolderTree'
import { Header } from '../components/Header'
import { Input } from '../components/Input'
import { LibraryPage } from '../components/LibraryPage'
import { Modal } from '../components/Modal'
import { ScopeActions } from '../components/ScopeActions'
import { TrackTable } from '../components/TrackTable'
import { ViewState } from '../components/ViewState'
import { fold, plural } from '../format'
import type { ScanFolder, Track, TrackSort } from '../ipc/library'
import {
  useAddFolder,
  useFolderListing,
  useFolders,
  useRemoveFolder,
  useRescan,
} from '../useLibrary'

/** Adding, removing and rescanning scan folders. */
function ScanFolders({ folders }: { folders: ScanFolder[] }) {
  const addFolder = useAddFolder()
  const removeFolder = useRemoveFolder()
  const rescan = useRescan()
  const [removing, setRemoving] = useState<ScanFolder | null>(null)

  return (
    <section aria-label="Scan folders" className="px-6 pb-6">
      <div className="mb-3 flex items-center gap-3">
        <h2 className="flex-1 text-xl font-bold">Scan folders</h2>
        <Link to="/library/folders/report" className="text-muted hover:text-fg text-sm">
          Scan report
        </Link>
        <Button variant="ghost" onClick={() => rescan.mutate()}>
          Rescan
        </Button>
        <Button onClick={() => addFolder.mutate()} disabled={addFolder.isPending}>
          Add folder
        </Button>
      </div>
      <ul className="flex flex-col gap-1">
        {folders.map((folder) => (
          <li key={folder.id} className="bg-elevated flex items-center gap-4 rounded-md px-4 py-2">
            <div className="min-w-0 flex-1">
              <p className="truncate text-sm" title={folder.path}>
                {folder.path}
              </p>
              <p className="text-muted text-xs">
                {folder.reachable ? plural(folder.trackCount, 'track') : 'Cannot be reached'}
              </p>
            </div>
            <Button
              variant="ghost"
              aria-label={`Remove ${folder.displayName}`}
              onClick={() => setRemoving(folder)}
            >
              Remove
            </Button>
          </li>
        ))}
      </ul>
      <Modal
        open={removing !== null}
        onOpenChange={(open) => !open && setRemoving(null)}
        title="Remove folder?"
        description={`Tracks from ${removing?.path ?? ''} will leave your library. The files stay on disk.`}
      >
        <div className="flex justify-end gap-3">
          <Button variant="ghost" onClick={() => setRemoving(null)}>
            Cancel
          </Button>
          <Button
            onClick={() => {
              if (removing) removeFolder.mutate(removing.id)
              setRemoving(null)
            }}
          >
            Remove folder
          </Button>
        </div>
      </Modal>
    </section>
  )
}

const byAlbum = (a: Track, b: Track) =>
  (a.album ?? '').localeCompare(b.album ?? '') ||
  (a.discNo ?? 1) - (b.discNo ?? 1) ||
  (a.trackNo ?? 0) - (b.trackNo ?? 0) ||
  a.title.localeCompare(b.title)

const SORTS: Record<TrackSort, (a: Track, b: Track) => number> = {
  title: (a, b) => a.title.localeCompare(b.title),
  artist: (a, b) => a.artist.localeCompare(b.artist) || byAlbum(a, b),
  album: byAlbum,
}

function DirectoryTracks({ directory }: { directory: Directory }) {
  const listing = useFolderListing(directory.folderId, directory.path)
  const [filter, setFilter] = useState('')
  const [order, setOrder] = useState<{ sort: TrackSort; descending: boolean }>({
    sort: 'album',
    descending: false,
  })
  if (!listing.data) return <ViewState error={listing.error} />
  // Takes in the subfolders too.
  const shuffle = (
    <ScopeActions
      scope={{ kind: 'folder', folderId: directory.folderId, path: directory.path }}
      shuffleLabel="Shuffle folder"
    />
  )
  if (listing.data.tracks.length === 0) {
    return (
      <div className="flex flex-col items-start gap-2 px-6">
        <p className="text-muted">No tracks directly in this folder.</p>
        {shuffle}
      </div>
    )
  }

  const words = fold(filter).split(/\s+/)
  const tracks = listing.data.tracks
    .filter((track) => {
      const text = fold(`${track.title} ${track.artist} ${track.album ?? ''}`)
      return words.every((word) => text.includes(word))
    })
    .sort((a, b) => (order.descending ? -1 : 1) * SORTS[order.sort](a, b))
  const onSort = (sort: TrackSort) =>
    setOrder((current) => ({ sort, descending: current.sort === sort && !current.descending }))

  return (
    <>
      <div className="flex items-center justify-between gap-4 px-4 pb-2">
        <Input
          aria-label="Filter folder tracks"
          placeholder="Filter"
          className="max-w-xs"
          value={filter}
          onChange={(event) => setFilter(event.target.value)}
        />
        {shuffle}
      </div>
      <TrackTable
        label="Folder tracks"
        total={tracks.length}
        trackAt={(index) => tracks[index]}
        scope={{ kind: 'tracks', ids: tracks.map((track) => track.id) }}
        sorting={{ ...order, onSort }}
      />
    </>
  )
}

function Folders() {
  const folders = useFolders()
  const [selected, setSelected] = useState<Directory | null>(null)
  if (!folders.data) return <ViewState error={folders.error} />
  // The selected folder may have been removed since.
  const directory = folders.data.some((folder) => folder.id === selected?.folderId)
    ? selected
    : null

  return (
    <>
      <ScanFolders folders={folders.data} />
      <div className="flex items-start gap-2">
        <ul aria-label="Directories" className="w-64 shrink-0 pl-4">
          {folders.data.map((folder) => (
            <FolderNode
              key={folder.id}
              directory={{ folderId: folder.id, path: '' }}
              name={folder.displayName}
              selected={directory}
              onSelect={setSelected}
            />
          ))}
        </ul>
        <div className="min-w-0 flex-1">
          {directory ? (
            <DirectoryTracks
              key={`${directory.folderId}/${directory.path}`}
              directory={directory}
            />
          ) : (
            <div className="flex flex-col items-start gap-2 px-6">
              <p className="text-muted">Choose a folder to see its tracks.</p>
              <ScopeActions scope={{ kind: 'library', query: {} }} shuffleLabel="Shuffle all" />
            </div>
          )}
        </div>
      </div>
    </>
  )
}

export function FoldersView() {
  return (
    <>
      <Header title="Folders" />
      <LibraryPage>
        <Folders />
      </LibraryPage>
    </>
  )
}

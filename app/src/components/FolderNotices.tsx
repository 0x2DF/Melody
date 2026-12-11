import { plural } from '../format'
import { useAddFolder, useFolders, useRescan } from '../useLibrary'
import { Button } from './Button'

/** Banners for folders that cannot be reached or hold no music. */
export function FolderNotices() {
  const folders = useFolders().data ?? []
  const rescan = useRescan()
  const addFolder = useAddFolder()
  const unreachable = folders.filter((folder) => !folder.reachable)
  const empty = folders.filter(
    (folder) => folder.reachable && folder.lastScanAt !== undefined && folder.trackCount === 0,
  )
  const names = (list: typeof folders) => list.map((folder) => folder.displayName).join(', ')
  const banner = 'bg-elevated mx-6 mb-4 flex items-center gap-4 rounded-md px-4 py-2 text-sm'

  return (
    <>
      {unreachable.length > 0 && (
        <div role="status" className={banner}>
          <p className="flex-1">
            {plural(unreachable.length, 'folder')} cannot be reached: {names(unreachable)}. Tracks
            there are unavailable until it returns.
          </p>
          <Button variant="ghost" onClick={() => rescan.mutate()}>
            Rescan
          </Button>
        </div>
      )}
      {empty.length > 0 && (
        <div role="status" className={banner}>
          <p className="flex-1">No supported audio files were found in {names(empty)}.</p>
          <Button variant="ghost" onClick={() => addFolder.mutate()}>
            Choose another folder
          </Button>
        </div>
      )}
    </>
  )
}

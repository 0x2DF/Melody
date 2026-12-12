import { useState } from 'react'
import { Link } from 'react-router'
import { plural } from '../format'
import type { ScanFolder } from '../ipc/library'
import { useAddFolder, useRemoveFolder, useRescan } from '../useLibrary'
import { Button } from './Button'
import { Modal } from './Modal'

/** Adding, removing and rescanning scan folders. */
export function ScanFolders({ folders }: { folders: ScanFolder[] }) {
  const addFolder = useAddFolder()
  const removeFolder = useRemoveFolder()
  const rescan = useRescan()
  const [removing, setRemoving] = useState<ScanFolder | null>(null)

  return (
    <section aria-label="Scan folders">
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
      {folders.length === 0 && <p className="text-muted">No folders are being scanned.</p>}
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

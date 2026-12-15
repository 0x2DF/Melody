import { useState } from 'react'
import { IoChevronDown, IoChevronForward, IoFolder } from 'react-icons/io5'
import { useFolderListing } from '../useLibrary'
import { cn } from './cn'

export interface Directory {
  folderId: string
  /** Relative to the scan folder; empty for the folder itself. */
  path: string
}

interface NodeProps {
  directory: Directory
  name: string
  /** The audio files in the folder and every folder below it. */
  trackCount: number
  selected: Directory | null
  onSelect: (directory: Directory) => void
}

export function FolderNode({ directory, name, trackCount, selected, onSelect }: NodeProps) {
  const [open, setOpen] = useState(false)
  const listing = useFolderListing(directory.folderId, directory.path, open)
  const folders = listing.data?.folders
  const current = selected?.folderId === directory.folderId && selected.path === directory.path
  const Chevron = open ? IoChevronDown : IoChevronForward

  return (
    <li>
      <div className={cn('hover:bg-hover flex items-center rounded-md', current && 'bg-elevated')}>
        <button
          type="button"
          aria-label={`${open ? 'Collapse' : 'Expand'} ${name}`}
          aria-expanded={open}
          onClick={() => setOpen(!open)}
          className={cn('text-muted p-2', folders?.length === 0 && 'invisible')}
        >
          <Chevron size={14} aria-hidden />
        </button>
        <button
          type="button"
          aria-current={current || undefined}
          onClick={() => onSelect(directory)}
          className="flex min-w-0 flex-1 items-center gap-2 py-1 pr-2 text-left text-sm"
        >
          <IoFolder className="text-muted shrink-0" aria-hidden />
          <span className="min-w-0 flex-1 truncate">{name}</span>{' '}
          <span className="text-muted shrink-0 text-xs tabular-nums">
            {trackCount} <span className="sr-only">{trackCount === 1 ? 'file' : 'files'}</span>
          </span>
        </button>
      </div>
      {open && folders && folders.length > 0 && (
        <ul className="pl-4">
          {folders.map((folder) => (
            <FolderNode
              key={folder.path}
              directory={{ folderId: directory.folderId, path: folder.path }}
              name={folder.name}
              trackCount={folder.trackCount}
              selected={selected}
              onSelect={onSelect}
            />
          ))}
        </ul>
      )}
    </li>
  )
}

import type { ReactNode } from 'react'
import { useFolders } from '../useLibrary'
import { EmptyLibrary } from './EmptyLibrary'
import { FolderNotices } from './FolderNotices'

/**
 * The body of a library view: notices, then its content or the empty state.
 * `beyondFolders` is for views that also show music from sources.
 */
export function LibraryPage({
  children,
  beyondFolders = false,
}: {
  children: ReactNode
  beyondFolders?: boolean
}) {
  const folders = useFolders()
  if (!beyondFolders && folders.data?.length === 0) return <EmptyLibrary />
  return (
    <>
      <FolderNotices />
      {children}
    </>
  )
}

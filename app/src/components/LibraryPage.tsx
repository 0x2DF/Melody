import type { ReactNode } from 'react'
import { useFolders } from '../useLibrary'
import { EmptyLibrary } from './EmptyLibrary'
import { FolderNotices } from './FolderNotices'

/** The body of a library view: notices, then its content or the empty state. */
export function LibraryPage({ children }: { children: ReactNode }) {
  const folders = useFolders()
  if (folders.data?.length === 0) return <EmptyLibrary />
  return (
    <>
      <FolderNotices />
      {children}
    </>
  )
}

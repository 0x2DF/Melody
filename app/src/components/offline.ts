import { useQuery } from '@tanstack/react-query'
import { cachePin, cacheStatus, cacheUnpin, type CacheRef } from '../ipc/cache'
import { run } from '../run'
import { useAccess } from '../stores/session'
import type { Action } from './ActionMenu'

export function useCacheStatus() {
  return useQuery({ queryKey: ['cache'], queryFn: cacheStatus })
}

/**
 * The menu entries that keep something offline, or stop doing so. Call the
 * result with what the menu belongs to; `remote` is whether any of it comes
 * from a source, as local files need no copy.
 */
export function useOfflineActions() {
  const allowed = useAccess('offline_cache')
  const pinned = useCacheStatus().data?.pinned
  return (ref: CacheRef, remote: boolean): Action[] => {
    if (pinned?.some(({ kind, id }) => kind === ref.kind && id === ref.id)) {
      return [{ label: 'Remove offline copy', onSelect: () => run(cacheUnpin([ref])) }]
    }
    return allowed && remote
      ? [{ label: 'Make available offline', onSelect: () => run(cachePin([ref])) }]
      : []
  }
}

import { useQueryClient } from '@tanstack/react-query'
import { useEffect } from 'react'
import { onCoreEvent } from './ipc/events'
import { useScanStore } from './stores/scan'

/** Keeps cached queries and mirrors in step with changes the core announces. */
export function useCoreEvents() {
  const client = useQueryClient()
  useEffect(() => {
    const invalidate = (...keys: string[]) =>
      keys.forEach((key) => void client.invalidateQueries({ queryKey: [key] }))
    const subscriptions = [
      onCoreEvent('settings:changed', (settings) => client.setQueryData(['settings'], settings)),
      onCoreEvent('scan:progress', (progress) => useScanStore.setState({ progress })),
      onCoreEvent('scan:finished', () => {
        useScanStore.setState({ progress: null })
        invalidate('folders', 'scan-report')
      }),
      onCoreEvent('library:changed', () => invalidate('library', 'search', 'folders')),
    ]
    return () => {
      for (const subscription of subscriptions) void subscription.then((unlisten) => unlisten())
    }
  }, [client])
}

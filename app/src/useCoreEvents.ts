import { useQueryClient } from '@tanstack/react-query'
import { useEffect } from 'react'
import { onCoreEvent } from './ipc/events'

/** Keeps cached queries in step with changes the core announces. */
export function useCoreEvents() {
  const client = useQueryClient()
  useEffect(() => {
    const subscription = onCoreEvent('settings:changed', (settings) => {
      client.setQueryData(['settings'], settings)
    })
    return () => {
      void subscription.then((unlisten) => unlisten())
    }
  }, [client])
}

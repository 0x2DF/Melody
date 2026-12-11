import { useMutation, useQuery } from '@tanstack/react-query'
import toast from 'react-hot-toast'
import { toAppError } from './ipc/errors'
import { settingsGet, settingsSet, type Settings } from './ipc/settings'

export function useSettings() {
  return useQuery({ queryKey: ['settings'], queryFn: settingsGet })
}

export function useSetSetting<K extends keyof Settings>(key: K) {
  // The new value reaches the cache through `settings:changed`.
  return useMutation({
    mutationFn: (value: Settings[K]) => settingsSet(key, value),
    onError: (error) => toast.error(toAppError(error).message),
  })
}

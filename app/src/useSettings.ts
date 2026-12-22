import { useMutation, useQuery } from '@tanstack/react-query'
import { settingsGet, settingsReset, settingsSet, type Settings } from './ipc/settings'
import { showError } from './notify'

export function useSettings() {
  return useQuery({ queryKey: ['settings'], queryFn: settingsGet })
}

/** Whether track lists have a Quality column. */
export const useShowQuality = () => useSettings().data?.['ui.showQuality'] ?? true

export function useSetSetting<K extends keyof Settings>(key: K) {
  // The new value reaches the cache through `settings:changed`.
  return useMutation({
    mutationFn: (value: Settings[K]) => settingsSet(key, value),
    onError: showError,
  })
}

export const useResetSettings = () => useMutation({ mutationFn: settingsReset, onError: showError })

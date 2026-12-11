import { transport } from './transport'

export interface Settings {
  'playback.queueBehaviour': 'replace' | 'add'
  'playback.gapless': boolean
  'playback.replayGain': boolean
  'recommendations.enabled': boolean
  'ui.sidebarCollapsed': boolean
}

export const settingsGet = () => transport().invoke<Settings>('settings_get')

export const settingsSet = <K extends keyof Settings>(key: K, value: Settings[K]) =>
  transport().invoke<Settings>('settings_set', { key, value })

export const settingsReset = () => transport().invoke<Settings>('settings_reset')

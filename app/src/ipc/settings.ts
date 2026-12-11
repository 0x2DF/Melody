import type { Settings } from './generated/Settings'
import { transport } from './transport'

export type { Settings }

export const settingsGet = () => transport().invoke<Settings>('settings_get')

export const settingsSet = <K extends keyof Settings>(key: K, value: Settings[K]) =>
  transport().invoke<Settings>('settings_set', { key, value })

export const settingsReset = () => transport().invoke<Settings>('settings_reset')

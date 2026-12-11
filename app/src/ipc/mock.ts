import type { Settings } from './settings'
import type { Transport } from './transport'

export const defaultSettings: Settings = {
  'playback.queueBehaviour': 'replace',
  'playback.gapless': true,
  'playback.replayGain': false,
  'recommendations.enabled': true,
  'ui.sidebarCollapsed': false,
}

/** An in-memory core for UI tests. */
export function createMockTransport() {
  let settings = { ...defaultSettings }
  const listeners = new Map<string, Set<(payload: never) => void>>()
  const calls: { command: string; args?: Record<string, unknown> }[] = []

  const emit = (event: string, payload: unknown) =>
    listeners.get(event)?.forEach((handler) => handler(payload as never))

  const changed = (next: Settings) => {
    settings = next
    emit('settings:changed', settings)
    return settings
  }

  const transport: Transport = {
    async invoke<T>(command: string, args?: Record<string, unknown>) {
      calls.push({ command, args })
      switch (command) {
        case 'settings_get':
          return settings as T
        case 'settings_set':
          return changed({ ...settings, [args?.key as string]: args?.value }) as T
        case 'settings_reset':
          return changed({ ...defaultSettings }) as T
        default:
          throw new Error(`unmocked command: ${command}`)
      }
    },
    async listen<T>(event: string, handler: (payload: T) => void) {
      const set = listeners.get(event) ?? new Set()
      listeners.set(event, set.add(handler as (payload: never) => void))
      return () => {
        set.delete(handler as (payload: never) => void)
      }
    },
  }

  return { transport, calls, emit }
}

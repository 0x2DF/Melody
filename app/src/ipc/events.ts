import type { Settings } from './settings'
import { transport } from './transport'

/** Core events and their payloads (SDS §5). */
export interface CoreEvents {
  'settings:changed': Settings
}

export const onCoreEvent = <E extends keyof CoreEvents>(
  event: E,
  handler: (payload: CoreEvents[E]) => void,
) => transport().listen<CoreEvents[E]>(event, handler)

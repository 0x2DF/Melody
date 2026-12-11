import type { ScanProgress } from './generated/ScanProgress'
import type { ScanSummary } from './generated/ScanSummary'
import type { Settings } from './generated/Settings'
import { transport } from './transport'

/** Core events and their payloads (SDS §5). */
export interface CoreEvents {
  'settings:changed': Settings
  'scan:progress': ScanProgress
  'scan:finished': ScanSummary
  'library:changed': null
}

export const onCoreEvent = <E extends keyof CoreEvents>(
  event: E,
  handler: (payload: CoreEvents[E]) => void,
) => transport().listen<CoreEvents[E]>(event, handler)

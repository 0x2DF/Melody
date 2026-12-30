import type { AppError } from './generated/AppError'
import type { AuthState } from './generated/AuthState'
import type { ManifestProgress } from './generated/ManifestProgress'
import type { PlayerPosition } from './generated/PlayerPosition'
import type { PlayerState } from './generated/PlayerState'
import type { RemoteResults } from './generated/RemoteResults'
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
  'player:state': PlayerState
  'player:position': PlayerPosition
  'player:error': AppError
  'queue:changed': null
  'playlists:changed': null
  'history:changed': null
  'auth:changed': AuthState
  'auth:error': AppError
  'sources:status': null
  'cache:changed': null
  'cache:error': AppError
  'manifest:progress': ManifestProgress
  'search:remote_results': RemoteResults
  'explore:changed': null
  'discoveries:changed': null
  'spectrogram:progress': { trackId: string; fraction: number }
  /** From the window rather than the core. */
  'window:minimized': null
}

export const onCoreEvent = <E extends keyof CoreEvents>(
  event: E,
  handler: (payload: CoreEvents[E]) => void,
) => transport().listen<CoreEvents[E]>(event, handler)

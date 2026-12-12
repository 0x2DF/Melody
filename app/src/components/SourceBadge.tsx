import type { Track } from '../ipc/library'
import { sourceName } from './source'

/** Where a track plays from. */
export function SourceBadge({ origin }: { origin: Track['origin'] }) {
  return (
    <span className="bg-elevated text-muted truncate rounded-full px-2 py-0.5 text-xs">
      {sourceName(origin)}
    </span>
  )
}

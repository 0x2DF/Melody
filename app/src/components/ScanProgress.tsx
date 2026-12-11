import { useScanStore } from '../stores/scan'

/** Shown while a scan is reading files. */
export function ScanProgress({ compact = false }: { compact?: boolean }) {
  const progress = useScanStore((state) => state.progress)
  // A scan that finds nothing new never reports a total, so stays quiet.
  if (!progress || progress.total === 0) return null
  const { processed, total } = progress
  const label = `Scanning: ${processed.toLocaleString()} of ${total.toLocaleString()} files`
  return (
    <div role="status" className="px-3 py-2 text-sm">
      {!compact && <p className="text-muted mb-1">{label}</p>}
      <progress
        className="accent-accent h-1 w-full"
        value={processed}
        max={total}
        aria-label={label}
      />
    </div>
  )
}

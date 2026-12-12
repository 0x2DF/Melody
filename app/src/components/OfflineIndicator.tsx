import { IoCloudOfflineOutline } from 'react-icons/io5'
import { useOnline } from '../hooks/useOnline'
import { cn } from './cn'

/** Says the device has no network, for as long as it has none. */
export function OfflineIndicator({ compact }: { compact: boolean }) {
  const online = useOnline()
  return (
    // Always present, so that a screen reader announces it appearing.
    <div role="status">
      {!online && (
        <p
          className={cn(
            'text-muted flex items-center gap-2 px-3 py-1 text-sm',
            compact && 'justify-center px-0',
          )}
          title="No network connection"
        >
          <IoCloudOfflineOutline size={18} aria-hidden />
          <span className={compact ? 'sr-only' : ''}>Offline</span>
        </p>
      )}
    </div>
  )
}

import { IoCloudDone, IoLockClosed, IoWarning } from 'react-icons/io5'
import type { Track } from '../ipc/library'

const STATES = {
  unavailable: { Icon: IoWarning, label: 'Unavailable' },
  locked: { Icon: IoLockClosed, label: 'Sign in to play' },
  cached: { Icon: IoCloudDone, label: 'Available offline' },
}

export function AvailabilityIndicator({ availability }: { availability: Track['availability'] }) {
  if (availability === 'available') return null
  const { Icon, label } = STATES[availability]
  return (
    <span role="img" aria-label={label} title={label} className="text-muted inline-flex">
      <Icon size={16} aria-hidden />
    </span>
  )
}

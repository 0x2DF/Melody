import { FaUser } from 'react-icons/fa'
import { avatarSrc, type UserSession } from '../ipc/auth'
import { cn } from './cn'

/** The user's picture, or a placeholder. The name beside it says who it is. */
export function Avatar({ user, className }: { user: UserSession; className?: string }) {
  const shape = cn('bg-elevated size-8 shrink-0 rounded-full', className)
  return user.avatarId ? (
    <img src={avatarSrc(user.avatarId)} alt="" className={cn(shape, 'object-cover')} />
  ) : (
    <span aria-hidden className={cn(shape, 'text-muted flex items-center justify-center')}>
      <FaUser />
    </span>
  )
}

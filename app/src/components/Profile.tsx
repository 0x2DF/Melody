import { Link } from 'react-router'
import { useSessionStore } from '../stores/session'
import { useUiStore } from '../stores/ui'
import { Avatar } from './Avatar'
import { Button } from './Button'
import { cn } from './cn'
import { TIER_NAMES } from './tiers'

/** The sidebar footer: who is signed in, or a way to sign in. */
export function SidebarProfile({ collapsed }: { collapsed: boolean }) {
  const auth = useSessionStore((state) => state.auth)
  const openSignIn = useUiStore((state) => state.setSignInOpen)
  if (!auth) return null
  const { user } = auth

  if (!user) {
    return (
      <Button
        className={cn('mb-2 w-full', collapsed && 'px-0 text-xs')}
        onClick={() => openSignIn(true)}
      >
        Sign in
      </Button>
    )
  }
  return (
    <Link
      to="/settings"
      aria-label={collapsed ? `Account: ${user.displayName}` : undefined}
      className={cn(
        'hover:bg-elevated mb-2 flex items-center gap-3 rounded-md p-2',
        collapsed && 'justify-center px-0',
      )}
    >
      <Avatar user={user} />
      {!collapsed && (
        <span className="min-w-0">
          <span className="block truncate font-semibold">{user.displayName}</span>
          <span className="text-muted block text-xs">{TIER_NAMES[user.tier]}</span>
        </span>
      )}
    </Link>
  )
}

/** The account control at the top of every view. */
export function HeaderAccount() {
  const auth = useSessionStore((state) => state.auth)
  const openSignIn = useUiStore((state) => state.setSignInOpen)
  if (!auth) return null

  return auth.user ? (
    <Link to="/settings" aria-label="Your account" className="rounded-full">
      <Avatar user={auth.user} />
    </Link>
  ) : (
    <Button className="px-4 py-1 text-sm" onClick={() => openSignIn(true)}>
      Sign in
    </Button>
  )
}

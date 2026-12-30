import type { Feature } from '../ipc/auth'
import { useSessionStore } from '../stores/session'
import { useUiStore } from '../stores/ui'
import { Button } from './Button'

/** What each gated view offers. */
const OFFERS: Partial<Record<Feature, string>> = {
  explore: 'Discover music from your catalog sources and public collections.',
  discoveries: 'Keep a list of songs to listen to again, on every device you sign in on.',
  radio: 'Listen to internet radio stations from around the world.',
  jam: 'Let friends on the same Wi-Fi add songs to what you are playing.',
}

/** Shown instead of a feature the current tier does not reach. */
export function GateSplash({ feature }: { feature: Feature }) {
  const user = useSessionStore((state) => state.auth?.user)
  const tier = useSessionStore((state) => state.auth?.tier)
  const openSignIn = useUiStore((state) => state.setSignInOpen)

  // Signed in, but not confirmed for too long.
  const stale = user && tier === 'unregistered'
  const title = !user
    ? 'Sign in to use this'
    : stale
      ? 'Connect to the internet'
      : 'Not available for your account'

  return (
    <div className="flex flex-col items-start gap-3 px-6 pb-8">
      <h2 className="text-2xl font-bold">{title}</h2>
      <p className="text-muted">{OFFERS[feature]}</p>
      {stale && <p>Melody has not been able to confirm your sign-in for 30 days.</p>}
      {!user && <Button onClick={() => openSignIn(true)}>Sign in</Button>}
    </div>
  )
}

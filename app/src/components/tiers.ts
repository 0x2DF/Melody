import type { Tier } from '../ipc/auth'

export const TIER_NAMES: Record<Tier, string> = {
  unregistered: 'Unregistered',
  registered: 'Registered',
  premium: 'Premium',
}

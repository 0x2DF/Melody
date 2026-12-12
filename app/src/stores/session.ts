import { create } from 'zustand'
import type { AuthState, Feature, Tier } from '../ipc/auth'

/** The core's account state; null until it has been read. */
interface SessionState {
  auth: AuthState | null
}

export const useSessionStore = create<SessionState>()(() => ({ auth: null }))

export const setAuth = (auth: AuthState) => useSessionStore.setState({ auth })

const RANK: Record<Tier, number> = { unregistered: 0, registered: 1, premium: 2 }

/**
 * Whether the tier that applies now is enough for `feature`; null until known.
 * The one place that decides what a gated view or control shows.
 */
export function useAccess(feature: Feature): boolean | null {
  return useSessionStore(({ auth }) => {
    if (!auth) return null
    const gate = auth.gates.find((gate) => gate.feature === feature)
    return RANK[auth.tier] >= RANK[gate?.minTier ?? 'registered']
  })
}

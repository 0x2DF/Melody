import { create } from 'zustand'
import type { PlayerState } from '../ipc/player'

/** A mirror of the core's player. Position changes often, so it is kept apart. */
interface PlayerStore {
  player: PlayerState | null
  positionMs: number
  durationMs?: number
}

export const usePlayerStore = create<PlayerStore>()(() => ({ player: null, positionMs: 0 }))

export const setPlayer = (player: PlayerState) =>
  usePlayerStore.setState({
    player,
    positionMs: player.positionMs,
    durationMs: player.durationMs,
  })

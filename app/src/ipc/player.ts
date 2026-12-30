import type { PlayerState } from './generated/PlayerState'
import type { PlayScope } from './generated/PlayScope'
import type { QueueState } from './generated/QueueState'
import type { Repeat } from './generated/Repeat'
import { transport } from './transport'

export type { PlayerPosition } from './generated/PlayerPosition'
export type { QueueItem } from './generated/QueueItem'
export type { PlayerState, PlayScope, QueueState, Repeat }

const invoke = <T = void>(command: string, args?: Record<string, unknown>) =>
  transport().invoke<T>(command, args)

export const playerGet = () => invoke<PlayerState>('player_get')
export const pause = () => invoke('pause')
export const toggle = () => invoke('toggle')
export const next = () => invoke('next')
export const previous = () => invoke('previous')
export const seek = (ms: number) => invoke('seek', { ms: Math.max(0, Math.round(ms)) })
export const setVolume = (volume: number) => invoke('set_volume', { volume })
export const setMuted = (muted: boolean) => invoke('set_muted', { muted })
export const setRepeat = (repeat: Repeat) => invoke('set_repeat', { repeat })
export const setShuffle = (shuffle: boolean) => invoke('set_shuffle', { shuffle })

export const queueGet = () => invoke<QueueState>('queue_get')
/** `start` is the picked track; `shuffle` is a shuffle action. */
export const queuePlay = (scope: PlayScope, start?: string, shuffle = false) =>
  invoke('queue_play', { scope, start, shuffle })
export const queueAdd = (scope: PlayScope) => invoke('queue_add', { scope })
export const queuePlayNext = (scope: PlayScope) => invoke('queue_play_next', { scope })
export const queuePlayEntry = (entryId: string) => invoke('queue_play_entry', { entryId })
export const queueMove = (entryId: string, toIndex: number) =>
  invoke('queue_move', { entryId, toIndex })
export const queueRemove = (entryId: string) => invoke('queue_remove', { entryId })
export const queueClear = () => invoke('queue_clear')

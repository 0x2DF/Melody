import { queueAdd, queuePlayNext, type PlayScope } from '../ipc/player'
import { run } from '../run'
import type { Action } from './ActionMenu'

/** "Play next" and "Add to queue" for a track, album or artist. */
export const queueActions = (scope: PlayScope, disabled = false): Action[] => [
  { label: 'Play next', disabled, onSelect: () => run(queuePlayNext(scope)) },
  { label: 'Add to queue', disabled, onSelect: () => run(queueAdd(scope)) },
]

import { arrayMove } from '@dnd-kit/sortable'
import { create } from 'zustand'
import { queueMove, type QueueState } from '../ipc/player'
import { run } from '../run'

/** A mirror of the core's queue, kept current while the queue is on screen. */
export const useQueueStore = create<{ queue: QueueState | null }>()(() => ({ queue: null }))

/** Reorders at once, and puts the old order back if the core refuses. */
export function moveEntry(entryId: string, to: number) {
  const previous = useQueueStore.getState().queue
  const from = previous?.entries.findIndex((entry) => entry.entryId === entryId) ?? -1
  if (!previous || from < 0 || from === to) return
  const current = previous.entries[previous.currentIndex]
  const entries = arrayMove(previous.entries, from, to)
  useQueueStore.setState({
    queue: { ...previous, entries, currentIndex: entries.indexOf(current) },
  })
  run(
    queueMove(entryId, to).catch((error: unknown) => {
      useQueueStore.setState({ queue: previous })
      throw error
    }),
  )
}

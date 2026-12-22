import {
  closestCenter,
  DndContext,
  KeyboardSensor,
  PointerSensor,
  useSensor,
  useSensors,
  type DragEndEvent,
} from '@dnd-kit/core'
import {
  SortableContext,
  sortableKeyboardCoordinates,
  useSortable,
  verticalListSortingStrategy,
} from '@dnd-kit/sortable'
import { CSS } from '@dnd-kit/utilities'
import { defaultRangeExtractor, useVirtualizer, type Range } from '@tanstack/react-virtual'
import { useCallback, useEffect, useRef, useState } from 'react'
import { IoClose, IoDesktopOutline, IoReorderTwo } from 'react-icons/io5'
import { onCoreEvent } from '../ipc/events'
import { queueClear, queueGet, queuePlayEntry, queueRemove, type QueueItem } from '../ipc/player'
import { run } from '../run'
import { moveEntry, useQueueStore } from '../stores/queue'
import { useUiStore } from '../stores/ui'
import { ActionMenu } from './ActionMenu'
import { Artwork } from './Artwork'
import { AvailabilityIndicator } from './AvailabilityIndicator'
import { Box } from './Box'
import { Button } from './Button'
import { cn } from './cn'
import { IconButton } from './IconButton'
import { revealActions } from './revealActions'
import { sourceName } from './source'
import { ViewState } from './ViewState'

const ROW_HEIGHT = 56
const HEADING_HEIGHT = 32

type EntryRow = { item: QueueItem; played: boolean; current: boolean }
type Row = { heading: string } | EntryRow

function rowsOf(entries: QueueItem[], currentIndex: number): Row[] {
  const rows: Row[] = []
  entries.forEach((item, index) => {
    if (index === 0 && currentIndex > 0) rows.push({ heading: 'History' })
    if (index === currentIndex) rows.push({ heading: 'Now playing' })
    if (index === currentIndex + 1) rows.push({ heading: 'Up next' })
    rows.push({ item, played: index < currentIndex, current: index === currentIndex })
  })
  return rows
}

const keyOf = (row: Row) => ('heading' in row ? row.heading : row.item.entryId)

function Entry({ item, played, current }: EntryRow) {
  const { track, entryId } = item
  const { attributes, listeners, setNodeRef, setActivatorNodeRef, transform, transition } =
    useSortable({ id: entryId })
  const unplayable = track.availability === 'unavailable' || track.availability === 'locked'

  return (
    <div
      ref={setNodeRef}
      style={{ transform: CSS.Translate.toString(transform), transition, height: ROW_HEIGHT }}
      className={cn(
        'hover:bg-hover flex items-center gap-2 rounded-md',
        (played || unplayable) && 'opacity-75',
      )}
    >
      <button
        type="button"
        ref={setActivatorNodeRef}
        {...attributes}
        {...listeners}
        aria-label={`Move ${track.title}`}
        className="text-muted hover:text-fg cursor-grab touch-none p-1"
      >
        <IoReorderTwo aria-hidden />
      </button>
      <button
        type="button"
        aria-label={`Play ${track.title}`}
        aria-current={current || undefined}
        disabled={unplayable}
        onClick={() => run(queuePlayEntry(entryId))}
        className="flex min-w-0 flex-1 items-center gap-2 text-left disabled:cursor-not-allowed"
      >
        <Artwork id={track.artworkId} size={64} className="size-10" />
        <span className="min-w-0">
          <span className={cn('block truncate text-sm', current && 'text-accent')}>
            {track.title}
          </span>
          <span className="text-muted block truncate text-xs">{track.artist}</span>
        </span>
      </button>
      <AvailabilityIndicator availability={track.availability} />
      <span
        role="img"
        aria-label={sourceName(track.origin)}
        title={sourceName(track.origin)}
        className="text-muted"
      >
        <IoDesktopOutline size={14} aria-hidden />
      </span>
      <ActionMenu
        label={`Options for ${track.title}`}
        actions={[
          {
            label: 'Add to playlist',
            disabled: !track.albumId,
            playlistScope: { kind: 'tracks', ids: [track.id] },
          },
          ...revealActions(track),
        ]}
      />
      <IconButton
        label={`Remove ${track.title}`}
        icon={IoClose}
        size={16}
        onClick={() => run(queueRemove(entryId))}
      />
    </div>
  )
}

function Entries({ entries, currentIndex }: { entries: QueueItem[]; currentIndex: number }) {
  const [scroll, setScroll] = useState<HTMLDivElement | null>(null)
  const [dragged, setDragged] = useState<string>()
  const rows = rowsOf(entries, currentIndex)
  const held = rows.findIndex((row) => 'item' in row && row.item.entryId === dragged)
  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 4 } }),
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
  )
  // The React Compiler is not used, so there is nothing for it to skip.
  // eslint-disable-next-line react-hooks/incompatible-library
  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scroll,
    // Rows move when the current entry changes, so sizes follow the row.
    getItemKey: (index) => keyOf(rows[index]),
    estimateSize: (index) => ('heading' in rows[index] ? HEADING_HEIGHT : ROW_HEIGHT),
    overscan: 8,
    // The row being dragged stays mounted while the list scrolls under it.
    rangeExtractor: (range: Range) => {
      const shown = defaultRangeExtractor(range)
      return held < 0 || shown.includes(held) ? shown : [...shown, held].sort((a, b) => a - b)
    },
  })

  // Open at what is playing.
  const opened = useRef(false)
  const playing = rows.findIndex((row) => 'heading' in row && row.heading === 'Now playing')
  useEffect(() => {
    if (opened.current || !scroll || playing < 0) return
    opened.current = true
    virtualizer.scrollToIndex(playing, { align: 'start' })
  }, [scroll, playing, virtualizer])

  const onDragEnd = ({ active, over }: DragEndEvent) => {
    setDragged(undefined)
    const to = entries.findIndex((entry) => entry.entryId === over?.id)
    if (to >= 0) moveEntry(String(active.id), to)
  }

  return (
    <div ref={setScroll} className="min-h-0 flex-1 overflow-y-auto px-2 pb-2">
      <DndContext
        sensors={sensors}
        collisionDetection={closestCenter}
        onDragStart={({ active }) => setDragged(String(active.id))}
        onDragCancel={() => setDragged(undefined)}
        onDragEnd={onDragEnd}
      >
        <SortableContext
          items={entries.map((entry) => entry.entryId)}
          strategy={verticalListSortingStrategy}
        >
          <div className="relative" style={{ height: virtualizer.getTotalSize() }}>
            {virtualizer.getVirtualItems().map((virtual) => {
              const row = rows[virtual.index]
              return (
                <div
                  key={virtual.key}
                  className="absolute inset-x-0"
                  // Not a transform, which would fight the drag's own.
                  style={{ top: virtual.start }}
                >
                  {'heading' in row ? (
                    <h3
                      className="text-muted px-2 pt-2 text-xs font-bold uppercase"
                      style={{ height: HEADING_HEIGHT }}
                    >
                      {row.heading}
                    </h3>
                  ) : (
                    <Entry {...row} />
                  )}
                </div>
              )
            })}
          </div>
        </SortableContext>
      </DndContext>
    </div>
  )
}

/** The Current Queue View, a panel beside the main view. */
export function QueuePanel() {
  const queue = useQueueStore((state) => state.queue)
  const setQueueOpen = useUiStore((state) => state.setQueueOpen)

  const [error, setError] = useState<unknown>(null)
  const load = useCallback(() => {
    queueGet().then(
      (queue) => {
        setError(null)
        useQueueStore.setState({ queue })
      },
      (failure: unknown) => setError(failure),
    )
  }, [])

  useEffect(() => {
    const subscriptions = [onCoreEvent('queue:changed', load), onCoreEvent('library:changed', load)]
    load()
    return () => {
      for (const subscription of subscriptions) void subscription.then((unlisten) => unlisten())
    }
  }, [load])

  return (
    <aside aria-label="Queue" className="flex w-80 shrink-0">
      <Box className="flex w-full flex-col">
        <div className="flex items-center gap-2 p-3">
          <h2 className="flex-1 text-lg font-bold">Queue</h2>
          {queue && queue.entries.length > 0 && (
            <Button variant="ghost" className="py-1 text-sm" onClick={() => run(queueClear())}>
              Clear
            </Button>
          )}
          <IconButton label="Close queue" icon={IoClose} onClick={() => setQueueOpen(false)} />
        </div>
        {!queue ? (
          <ViewState error={error} onRetry={load} />
        ) : queue.entries.length === 0 ? (
          <p className="text-muted px-4 text-sm">
            The queue is empty. Play something, or use “Add to queue” on any track.
          </p>
        ) : (
          <Entries entries={queue.entries} currentIndex={queue.currentIndex} />
        )}
      </Box>
    </aside>
  )
}

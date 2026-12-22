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
  arrayMove,
  SortableContext,
  sortableKeyboardCoordinates,
  useSortable,
  verticalListSortingStrategy,
} from '@dnd-kit/sortable'
import { CSS } from '@dnd-kit/utilities'
import { useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { IoPlay, IoReorderTwo } from 'react-icons/io5'
import { Link, useNavigate } from 'react-router'
import { formatDuration, formatQuality } from '../format'
import { queuePlay } from '../ipc/player'
import { playlistMove, type PlaylistDetail, type PlaylistItem } from '../ipc/playlists'
import { showError } from '../notify'
import { run } from '../run'
import { usePlayerStore } from '../stores/player'
import { useShowQuality } from '../useSettings'
import { ActionMenu } from './ActionMenu'
import { Artwork } from './Artwork'
import { AvailabilityIndicator } from './AvailabilityIndicator'
import { cn } from './cn'
import { LikeButton } from './LikeButton'
import { useOfflineActions } from './offline'
import { queueActions } from './queueActions'
import { revealActions } from './revealActions'
import { SourceBadge } from './SourceBadge'
import { useListVirtualizer } from './useListVirtualizer'

const ROW_HEIGHT = 56
const GRID =
  'grid-cols-[1.5rem_3rem_minmax(0,4fr)_minmax(0,3fr)_5rem_2.25rem_2rem_4rem_2.25rem] @2xl:grid-cols-[1.5rem_3rem_minmax(0,4fr)_minmax(0,3fr)_minmax(0,3fr)_5rem_2.25rem_2rem_4rem_2.25rem]'
/** With a column for how many times each track was played. */
const GRID_PLAYS =
  'grid-cols-[1.5rem_3rem_minmax(0,4fr)_minmax(0,3fr)_5rem_2.25rem_2rem_4rem_4rem_2.25rem] @2xl:grid-cols-[1.5rem_3rem_minmax(0,4fr)_minmax(0,3fr)_minmax(0,3fr)_5rem_2.25rem_2rem_4rem_4rem_2.25rem]'
/** Added to the columns above when there is a Quality column. */
const GRID_QUALITY =
  '@3xl:grid-cols-[1.5rem_3rem_minmax(0,4fr)_minmax(0,3fr)_minmax(0,3fr)_6rem_5rem_2.25rem_2rem_4rem_2.25rem]'
const GRID_PLAYS_QUALITY =
  '@3xl:grid-cols-[1.5rem_3rem_minmax(0,4fr)_minmax(0,3fr)_minmax(0,3fr)_6rem_5rem_2.25rem_2rem_4rem_4rem_2.25rem]'
const wide = 'hidden @2xl:flex'
/** The Quality column needs more room still. */
const widest = 'hidden @3xl:flex'

function gridOf(counted: boolean, showQuality: boolean) {
  if (counted) return cn(GRID_PLAYS, showQuality && GRID_PLAYS_QUALITY)
  return cn(GRID, showQuality && GRID_QUALITY)
}

interface RowProps {
  item: PlaylistItem
  index: number
  top: number
  playlistId: string
  editable: boolean
  /** Whether each entry says how many times it was played. */
  counted: boolean
  /** Asks before removing, for the last entry. */
  onRemove: (item: PlaylistItem) => void
}

function Row({ item, index, top, playlistId, editable, counted, onRemove }: RowProps) {
  const navigate = useNavigate()
  const offline = useOfflineActions()
  const showQuality = useShowQuality()
  const { track } = item
  const playingId = usePlayerStore((state) => state.player?.current?.track.id)
  const sortable = useSortable({ id: item.id, disabled: !editable })
  const { attributes, listeners, setNodeRef, setActivatorNodeRef, transform, transition } = sortable
  const playable = track.availability === 'available' || track.availability === 'cached'
  const inLibrary = track.albumId !== ''
  const play = () => {
    if (playable) run(queuePlay({ kind: 'playlist', id: playlistId }, item.id))
  }
  const link = 'hover:text-fg truncate hover:underline'

  return (
    <div
      className="absolute inset-x-0"
      // Not a transform, which would fight the drag's own.
      style={{ top, height: ROW_HEIGHT }}
    >
      <div
        ref={setNodeRef}
        role="row"
        aria-rowindex={index + 2}
        onDoubleClick={(event) => {
          if (!(event.target as Element).closest('a, button')) play()
        }}
        style={{ transform: CSS.Translate.toString(transform), transition, height: ROW_HEIGHT }}
        className={cn(
          'group text-muted hover:bg-hover grid items-center gap-4 rounded-md px-4 text-sm',
          gridOf(counted, showQuality),
          track.availability === 'unavailable' && 'opacity-75',
        )}
      >
        <div role="cell">
          {editable && (
            <button
              type="button"
              ref={setActivatorNodeRef}
              {...attributes}
              {...listeners}
              aria-label={`Move ${track.title}`}
              className="text-muted hover:text-fg cursor-grab touch-none"
            >
              <IoReorderTwo aria-hidden />
            </button>
          )}
        </div>
        <div role="cell" className="relative">
          <span className="group-focus-within:invisible group-hover:invisible">{index + 1}</span>
          <button
            type="button"
            aria-label={`Play ${track.title}`}
            disabled={!playable}
            onClick={play}
            className="text-fg disabled:text-muted absolute -inset-y-2 left-0 pr-3 opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 disabled:cursor-not-allowed"
          >
            <IoPlay aria-hidden />
          </button>
        </div>
        <div role="cell" className="flex min-w-0 items-center gap-3">
          <Artwork id={track.artworkId} size={64} className="size-10" />
          <span
            className={cn('truncate', track.id === playingId ? 'text-accent' : 'text-fg')}
            title={track.title}
          >
            {track.title}
          </span>
          {item.addedBy === 'autofill' && (
            <span className="bg-elevated text-muted shrink-0 rounded-pill px-2 py-0.5 text-xs">
              Suggested
            </span>
          )}
        </div>
        <div role="cell" className="flex min-w-0">
          {track.artistId ? (
            <Link to={`/artist/${track.artistId}`} className={link}>
              {track.artist}
            </Link>
          ) : (
            <span className="truncate">{track.artist}</span>
          )}
        </div>
        <div role="cell" className={cn(wide, 'min-w-0')}>
          {inLibrary ? (
            <Link to={`/album/${track.albumId}`} className={link}>
              {track.album}
            </Link>
          ) : (
            <span className="truncate">{track.album}</span>
          )}
        </div>
        {showQuality && (
          <div role="cell" className={cn(widest, 'whitespace-nowrap')}>
            {formatQuality(track)}
          </div>
        )}
        <div role="cell" className="flex min-w-0">
          <SourceBadge origin={track.origin} />
        </div>
        <div role="cell">
          <LikeButton track={track} size={18} className="p-1" />
        </div>
        <div role="cell">
          <AvailabilityIndicator availability={track.availability} />
        </div>
        {counted && (
          <div role="cell" className="text-right tabular-nums">
            {item.plays}
          </div>
        )}
        <div role="cell" className="text-right tabular-nums">
          {track.durationMs !== undefined && formatDuration(track.durationMs)}
        </div>
        <div role="cell">
          <ActionMenu
            label={`Options for ${track.title}`}
            actions={[
              ...queueActions({ kind: 'tracks', ids: [track.id] }, !playable),
              {
                label: 'Add to playlist',
                disabled: !inLibrary,
                playlistScope: { kind: 'tracks', ids: [track.id] },
              },
              ...revealActions(track),
              ...offline({ kind: 'track', id: track.id }, track.origin !== 'library'),
              {
                label: 'Go to album',
                disabled: !inLibrary,
                onSelect: () => void navigate(`/album/${track.albumId}`),
              },
              {
                label: 'Go to artist',
                disabled: !track.artistId,
                onSelect: () => void navigate(`/artist/${track.artistId}`),
              },
              ...(editable
                ? [{ label: 'Remove from playlist', onSelect: () => onRemove(item) }]
                : []),
            ]}
          />
        </div>
      </div>
    </div>
  )
}

/** The entries of a playlist, in order, reorderable by dragging when editable. */
export function PlaylistTable({
  detail,
  onRemove,
}: {
  detail: PlaylistDetail
  onRemove: (item: PlaylistItem) => void
}) {
  const client = useQueryClient()
  const { items, playlist } = detail
  const editable = playlist.kind !== 'most_played'
  const counted = playlist.kind === 'most_played'
  const showQuality = useShowQuality()
  const [dragged, setDragged] = useState<string>()
  const held = items.findIndex((item) => item.id === dragged)
  const { listRef, virtualizer, margin } = useListVirtualizer(items.length, ROW_HEIGHT, held)
  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 4 } }),
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
  )
  const key = ['playlists', playlist.id]

  const onDragEnd = ({ active, over }: DragEndEvent) => {
    setDragged(undefined)
    const from = items.findIndex((item) => item.id === active.id)
    const to = items.findIndex((item) => item.id === over?.id)
    if (from < 0 || to < 0 || from === to) return
    // Shown at once; put back if the core refuses.
    const before = client.getQueryData<PlaylistDetail>(key)
    client.setQueryData<PlaylistDetail>(key, { ...detail, items: arrayMove(items, from, to) })
    playlistMove(playlist.id, String(active.id), to).catch((error: unknown) => {
      client.setQueryData(key, before)
      showError(error)
    })
  }

  return (
    <div
      role="table"
      aria-label="Tracks"
      aria-rowcount={items.length + 1}
      className="@container px-2 pb-4"
    >
      <div role="rowgroup">
        <div
          role="row"
          className={cn(
            'text-muted border-elevated grid items-center gap-4 border-b px-4 py-2 text-sm',
            gridOf(counted, showQuality),
          )}
        >
          <div role="columnheader" aria-label="Reorder" />
          <div role="columnheader">#</div>
          <div role="columnheader">Title</div>
          <div role="columnheader">Artist</div>
          <div role="columnheader" className={wide}>
            Album
          </div>
          {showQuality && (
            <div role="columnheader" className={widest}>
              Quality
            </div>
          )}
          <div role="columnheader">Source</div>
          <div role="columnheader" aria-label="Favorite" />
          <div role="columnheader" aria-label="Availability" />
          {counted && (
            <div role="columnheader" className="text-right">
              Plays
            </div>
          )}
          <div role="columnheader" className="text-right">
            Time
          </div>
          <div role="columnheader" aria-label="Options" />
        </div>
      </div>
      <DndContext
        sensors={sensors}
        collisionDetection={closestCenter}
        onDragStart={({ active }) => setDragged(String(active.id))}
        onDragCancel={() => setDragged(undefined)}
        onDragEnd={onDragEnd}
      >
        <SortableContext
          items={items.map((item) => item.id)}
          strategy={verticalListSortingStrategy}
        >
          <div
            ref={listRef}
            role="rowgroup"
            className="relative"
            style={{ height: virtualizer.getTotalSize() }}
          >
            {virtualizer.getVirtualItems().map((row) => (
              <Row
                key={items[row.index].id}
                item={items[row.index]}
                index={row.index}
                top={row.start - margin}
                playlistId={playlist.id}
                editable={editable}
                counted={counted}
                onRemove={onRemove}
              />
            ))}
          </div>
        </SortableContext>
      </DndContext>
    </div>
  )
}

import { useEffect } from 'react'
import { IoArrowDown, IoArrowUp, IoPlay } from 'react-icons/io5'
import { Link, useNavigate } from 'react-router'
import { formatDuration, formatQuality } from '../format'
import type { Track, TrackSort } from '../ipc/library'
import { queuePlay, type PlayScope } from '../ipc/player'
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
/** Shown only where the table has room. */
const wide = 'hidden @2xl:flex'
/** The Quality column needs more room still. */
const widest = 'hidden @3xl:flex'

export interface Sorting {
  sort: TrackSort
  descending: boolean
  onSort: (sort: TrackSort) => void
}

interface Props {
  label: string
  total: number
  /** `undefined` while that part of the list is loading. */
  trackAt: (index: number) => Track | undefined
  /** What picking a row plays from. */
  scope: PlayScope
  onRange?: (first: number, last: number) => void
  sorting?: Sorting
  /** Album pages number rows by disc and track and omit the album. */
  variant?: 'list' | 'album'
}

const COLUMNS = {
  list: 'grid-cols-[3rem_minmax(0,4fr)_minmax(0,3fr)_2.25rem_2rem_4rem_2.25rem] @2xl:grid-cols-[3rem_minmax(0,4fr)_minmax(0,3fr)_minmax(0,3fr)_2.25rem_2rem_4rem_2.25rem]',
  album: 'grid-cols-[3rem_minmax(0,4fr)_minmax(0,3fr)_2.25rem_2rem_4rem_2.25rem]',
}
/** Added to the columns above when there is a Quality column. */
const QUALITY_COLUMNS = {
  list: '@3xl:grid-cols-[3rem_minmax(0,4fr)_minmax(0,3fr)_minmax(0,3fr)_6rem_2.25rem_2rem_4rem_2.25rem]',
  album: '@3xl:grid-cols-[3rem_minmax(0,4fr)_minmax(0,3fr)_6rem_2.25rem_2rem_4rem_2.25rem]',
}

function HeaderCell({
  label,
  sort,
  sorting,
  className,
}: {
  label: string
  sort: TrackSort
  sorting?: Sorting
  className?: string
}) {
  const active = sorting?.sort === sort
  const Arrow = sorting?.descending ? IoArrowDown : IoArrowUp
  const order = sorting?.descending ? 'descending' : 'ascending'
  return (
    <div role="columnheader" aria-sort={active ? order : undefined} className={className}>
      {sorting ? (
        <button
          type="button"
          onClick={() => sorting.onSort(sort)}
          className={cn('hover:text-fg flex items-center gap-1', active && 'text-fg')}
        >
          {label}
          {active && <Arrow aria-hidden />}
        </button>
      ) : (
        label
      )}
    </div>
  )
}

function trackNumber(track: Track | undefined, index: number, variant: 'list' | 'album') {
  if (variant === 'list' || !track?.trackNo) return index + 1
  return (track.discNo ?? 1) > 1 ? `${track.discNo}-${track.trackNo}` : track.trackNo
}

/** A virtualised table of tracks. */
export function TrackTable({
  label,
  total,
  trackAt,
  scope,
  onRange,
  sorting,
  variant = 'list',
}: Props) {
  const navigate = useNavigate()
  const offline = useOfflineActions()
  const showQuality = useShowQuality()
  const playingId = usePlayerStore((state) => state.player?.current?.track.id)
  const { listRef, virtualizer, margin } = useListVirtualizer(total, ROW_HEIGHT)
  const rows = virtualizer.getVirtualItems()
  const first = rows[0]?.index ?? 0
  const last = rows.at(-1)?.index ?? 0
  useEffect(() => {
    onRange?.(first, last)
  }, [first, last, onRange])

  const grid = cn(
    'grid items-center gap-4 px-4',
    COLUMNS[variant],
    showQuality && QUALITY_COLUMNS[variant],
  )
  const link = 'hover:text-fg truncate hover:underline'

  return (
    <div role="table" aria-label={label} aria-rowcount={total + 1} className="@container px-2 pb-4">
      <div role="rowgroup">
        <div role="row" className={cn(grid, 'text-muted border-elevated border-b py-2 text-sm')}>
          <div role="columnheader">#</div>
          <HeaderCell label="Title" sort="title" sorting={sorting} />
          <HeaderCell label="Artist" sort="artist" sorting={sorting} />
          {variant === 'list' && (
            <HeaderCell label="Album" sort="album" sorting={sorting} className={wide} />
          )}
          {showQuality && (
            <div role="columnheader" className={widest}>
              Quality
            </div>
          )}
          <div role="columnheader" aria-label="Favorite" />
          <div role="columnheader" aria-label="Availability" />
          <div role="columnheader" className="text-right">
            Time
          </div>
          <div role="columnheader" aria-label="Options" />
        </div>
      </div>
      <div
        ref={listRef}
        role="rowgroup"
        className="relative"
        style={{ height: virtualizer.getTotalSize() }}
      >
        {rows.map((row) => {
          const track = trackAt(row.index)
          const playable = track?.availability === 'available' || track?.availability === 'cached'
          const play = () => {
            if (track && playable) run(queuePlay(scope, track.id))
          }
          return (
            <div
              key={row.key}
              role="row"
              aria-rowindex={row.index + 2}
              onDoubleClick={(event) => {
                if (!(event.target as Element).closest('a, button')) play()
              }}
              className={cn(
                grid,
                'group text-muted hover:bg-hover absolute inset-x-0 top-0 rounded-md text-sm',
                track?.availability === 'unavailable' && 'opacity-75',
              )}
              style={{ height: ROW_HEIGHT, transform: `translateY(${row.start - margin}px)` }}
            >
              <div role="cell" className="relative">
                <span className="group-focus-within:invisible group-hover:invisible">
                  {trackNumber(track, row.index, variant)}
                </span>
                {track && (
                  <button
                    type="button"
                    aria-label={`Play ${track.title}`}
                    disabled={!playable}
                    onClick={play}
                    className="text-fg disabled:text-muted absolute -inset-y-2 left-0 pr-3 opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 disabled:cursor-not-allowed"
                  >
                    <IoPlay aria-hidden />
                  </button>
                )}
              </div>
              {track ? (
                <>
                  <div role="cell" className="flex min-w-0 items-center gap-3">
                    <Artwork id={track.artworkId} size={64} className="size-10" />
                    <span
                      className={cn('truncate', track.id === playingId ? 'text-accent' : 'text-fg')}
                      title={track.title}
                    >
                      {track.title}
                    </span>
                    {track.origin !== 'library' && <SourceBadge origin={track.origin} />}
                  </div>
                  <div role="cell" className="flex min-w-0">
                    <Link to={`/artist/${track.artistId}`} className={link}>
                      {track.artist}
                    </Link>
                  </div>
                  {variant === 'list' && (
                    <div role="cell" className={cn(wide, 'min-w-0')}>
                      <Link to={`/album/${track.albumId}`} className={link}>
                        {track.album}
                      </Link>
                    </div>
                  )}
                  {showQuality && (
                    <div role="cell" className={cn(widest, 'whitespace-nowrap')}>
                      {formatQuality(track)}
                    </div>
                  )}
                  <div role="cell">
                    <LikeButton track={track} size={18} className="p-1" />
                  </div>
                  <div role="cell">
                    <AvailabilityIndicator availability={track.availability} />
                  </div>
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
                          playlistScope: { kind: 'tracks', ids: [track.id] },
                        },
                        ...revealActions(track),
                        ...offline({ kind: 'track', id: track.id }, track.origin !== 'library'),
                        {
                          label: 'Go to album',
                          onSelect: () => void navigate(`/album/${track.albumId}`),
                        },
                        {
                          label: 'Go to artist',
                          onSelect: () => void navigate(`/artist/${track.artistId}`),
                        },
                      ]}
                    />
                  </div>
                </>
              ) : (
                <div role="cell">Loading…</div>
              )}
            </div>
          )
        })}
      </div>
    </div>
  )
}

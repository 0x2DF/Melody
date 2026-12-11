import { useEffect } from 'react'
import { IoArrowDown, IoArrowUp } from 'react-icons/io5'
import { Link } from 'react-router'
import { formatDuration } from '../format'
import type { Track, TrackSort } from '../ipc/library'
import { Artwork } from './Artwork'
import { AvailabilityIndicator } from './AvailabilityIndicator'
import { cn } from './cn'
import { useListVirtualizer } from './useListVirtualizer'

const ROW_HEIGHT = 56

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
  onRange?: (first: number, last: number) => void
  sorting?: Sorting
  /** Album pages number rows by disc and track and omit the album. */
  variant?: 'list' | 'album'
}

const COLUMNS = {
  list: 'grid-cols-[3rem_minmax(0,4fr)_minmax(0,3fr)_minmax(0,3fr)_2rem_4rem]',
  album: 'grid-cols-[3rem_minmax(0,4fr)_minmax(0,3fr)_2rem_4rem]',
}

function HeaderCell({
  label,
  sort,
  sorting,
}: {
  label: string
  sort: TrackSort
  sorting?: Sorting
}) {
  const active = sorting?.sort === sort
  const Arrow = sorting?.descending ? IoArrowDown : IoArrowUp
  const order = sorting?.descending ? 'descending' : 'ascending'
  return (
    <div role="columnheader" aria-sort={active ? order : undefined}>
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
export function TrackTable({ label, total, trackAt, onRange, sorting, variant = 'list' }: Props) {
  const { listRef, virtualizer, margin } = useListVirtualizer(total, ROW_HEIGHT)
  const rows = virtualizer.getVirtualItems()
  const first = rows[0]?.index ?? 0
  const last = rows.at(-1)?.index ?? 0
  useEffect(() => {
    onRange?.(first, last)
  }, [first, last, onRange])

  const grid = cn('grid items-center gap-4 px-4', COLUMNS[variant])
  const link = 'hover:text-fg truncate hover:underline'

  return (
    <div role="table" aria-label={label} aria-rowcount={total + 1} className="px-2 pb-4">
      <div role="rowgroup">
        <div role="row" className={cn(grid, 'text-muted border-elevated border-b py-2 text-sm')}>
          <div role="columnheader">#</div>
          <HeaderCell label="Title" sort="title" sorting={sorting} />
          <HeaderCell label="Artist" sort="artist" sorting={sorting} />
          {variant === 'list' && <HeaderCell label="Album" sort="album" sorting={sorting} />}
          <div role="columnheader" aria-label="Availability" />
          <div role="columnheader" className="text-right">
            Time
          </div>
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
          return (
            <div
              key={row.key}
              role="row"
              aria-rowindex={row.index + 2}
              className={cn(
                grid,
                'text-muted hover:bg-hover absolute inset-x-0 top-0 rounded-md text-sm',
                track?.availability === 'unavailable' && 'opacity-50',
              )}
              style={{ height: ROW_HEIGHT, transform: `translateY(${row.start - margin}px)` }}
            >
              <div role="cell">{trackNumber(track, row.index, variant)}</div>
              {track ? (
                <>
                  <div role="cell" className="flex min-w-0 items-center gap-3">
                    <Artwork id={track.artworkId} size={64} className="size-10" />
                    <span className="text-fg truncate" title={track.title}>
                      {track.title}
                    </span>
                  </div>
                  <div role="cell" className="flex min-w-0">
                    <Link to={`/artist/${track.artistId}`} className={link}>
                      {track.artist}
                    </Link>
                  </div>
                  {variant === 'list' && (
                    <div role="cell" className="flex min-w-0">
                      <Link to={`/album/${track.albumId}`} className={link}>
                        {track.album}
                      </Link>
                    </div>
                  )}
                  <div role="cell">
                    <AvailabilityIndicator availability={track.availability} />
                  </div>
                  <div role="cell" className="text-right tabular-nums">
                    {track.durationMs !== undefined && formatDuration(track.durationMs)}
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

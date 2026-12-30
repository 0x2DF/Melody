import { useMutation, useQuery } from '@tanstack/react-query'
import { useEffect, useMemo, useRef, useState } from 'react'
import { IoPlay, IoRefresh } from 'react-icons/io5'
import { MdFavorite } from 'react-icons/md'
import { ActionMenu } from '../components/ActionMenu'
import { Button } from '../components/Button'
import { cn } from '../components/cn'
import { ConfirmModal } from '../components/ConfirmModal'
import { DiscoveryModal } from '../components/DiscoveryForm'
import { DiscoveryPlayer } from '../components/DiscoveryPlayer'
import { GateSplash } from '../components/GateSplash'
import { Header } from '../components/Header'
import { IconButton } from '../components/IconButton'
import { Input } from '../components/Input'
import { useListVirtualizer } from '../components/useListVirtualizer'
import { ViewState } from '../components/ViewState'
import { fold, plural } from '../format'
import {
  discoveriesExport,
  discoveriesImport,
  discoveriesList,
  discoveriesSync,
  discoveryDelete,
  discoveryOpen,
  discoveryUpdate,
  type Discovery,
  type DiscoveryStatus,
} from '../ipc/discoveries'
import { showError, showSuccess } from '../notify'
import { run } from '../run'
import { useAccess, useSessionStore } from '../stores/session'

const ROW_HEIGHT = 56
/** After this many unplayable songs in a row, something else is wrong. */
const MAX_FAILURES = 4

const STATUSES: { value: DiscoveryStatus; label: string }[] = [
  { value: 'to_listen', label: 'To listen' },
  { value: 'added', label: 'Added' },
  { value: 'dismissed', label: 'Dismissed' },
]
const SORTS = {
  newest: 'Newest first',
  title: 'By title',
  artist: 'By artist',
  genre: 'By genre',
}
type Sort = keyof typeof SORTS

interface Filters {
  text: string
  status: DiscoveryStatus | 'all'
  genre: string
  favorites: boolean
}

function matches(song: Discovery, { text, status, genre, favorites }: Filters) {
  if (status !== 'all' && song.status !== status) return false
  if (favorites && !song.favorite) return false
  // A genre includes the ones nested in it.
  if (genre && song.genre !== genre && !song.genre?.startsWith(`${genre}/`)) return false
  const words = fold(text).split(/\s+/).filter(Boolean)
  const names = fold([song.title, song.artist, song.album, song.genre, song.note].join(' '))
  return words.every((word) => names.includes(word))
}

function sorted(songs: Discovery[], sort: Sort) {
  if (sort === 'newest') return songs
  // Songs without the name sorted by come last.
  const name = (song: Discovery) => song[sort] || '\uffff'
  return [...songs].sort((a, b) => name(a).localeCompare(name(b)) || a.title.localeCompare(b.title))
}

const genresOf = (songs: Discovery[]) =>
  [...new Set(songs.flatMap(({ genre }) => (genre ? [genre, genre.split('/')[0]!] : [])))].sort(
    (a, b) => a.localeCompare(b),
  )

const nameOf = (song: Discovery) => song.title || song.artist

function Rows({
  songs,
  currentId,
  onPlay,
  onEdit,
  onDelete,
}: {
  songs: Discovery[]
  currentId?: string
  onPlay: (song: Discovery) => void
  onEdit: (song: Discovery) => void
  onDelete: (song: Discovery) => void
}) {
  const { listRef, virtualizer, margin } = useListVirtualizer(songs.length, ROW_HEIGHT)
  return (
    <div
      ref={listRef}
      role="list"
      aria-label="Discoveries"
      className="relative mx-2 mb-4"
      style={{ height: virtualizer.getTotalSize() }}
    >
      {virtualizer.getVirtualItems().map((row) => {
        const song = songs[row.index]
        if (!song) return null
        const name = nameOf(song)
        return (
          <div
            key={song.id}
            role="listitem"
            onDoubleClick={(event) => {
              if (!(event.target as Element).closest('a, button')) onPlay(song)
            }}
            className="group hover:bg-hover absolute inset-x-0 top-0 flex items-center gap-3 rounded-md px-4 text-sm"
            style={{ height: ROW_HEIGHT, transform: `translateY(${row.start - margin}px)` }}
          >
            <IconButton label={`Preview ${name}`} icon={IoPlay} onClick={() => onPlay(song)} />
            <div className="min-w-0 flex-1">
              <p
                className={cn(
                  'truncate',
                  song.id === currentId ? 'text-accent' : 'text-fg',
                  song.status === 'dismissed' && 'line-through',
                )}
              >
                {song.title || 'Unknown title'}
              </p>
              <p className="text-muted truncate">
                {[song.artist || 'Unknown artist', song.album].filter(Boolean).join(' · ')}
              </p>
            </div>
            {!(song.title && song.artist) && <span className="text-muted">Needs details</span>}
            {song.addedVia === 'assistant' && (
              <span className="text-muted">Added by assistant</span>
            )}
            <span className="text-muted hidden w-40 truncate @2xl:block">{song.genre}</span>
            {song.favorite && (
              <MdFavorite role="img" aria-label="Favorite" size={18} className="text-accent" />
            )}
            <ActionMenu
              label={`Options for ${name}`}
              actions={[
                {
                  label: song.favorite ? 'Remove from favorites' : 'Mark as favorite',
                  onSelect: () => run(discoveryUpdate(song.id, { favorite: !song.favorite })),
                },
                ...STATUSES.filter(({ value }) => value !== song.status).map(
                  ({ value, label }) => ({
                    label: `Move to ${label}`,
                    onSelect: () => run(discoveryUpdate(song.id, { status: value })),
                  }),
                ),
                { label: 'Edit', onSelect: () => onEdit(song) },
                {
                  label: 'Search in browser',
                  onSelect: () => run(discoveryOpen(song.id, 'search')),
                },
                ...(song.referenceUrl
                  ? [
                      {
                        label: 'Open reference',
                        onSelect: () => run(discoveryOpen(song.id, 'reference')),
                      },
                    ]
                  : []),
                { label: 'Delete', onSelect: () => onDelete(song) },
              ]}
            />
          </div>
        )
      })}
    </div>
  )
}

const select = 'border-control bg-elevated text-fg rounded-md border px-3 py-2 text-sm'

function Discoveries({ userId }: { userId?: string }) {
  const list = useQuery({ queryKey: ['discoveries', userId], queryFn: discoveriesList })
  const [filters, setFilters] = useState<Filters>({
    text: '',
    status: 'to_listen',
    genre: '',
    favorites: false,
  })
  const [sort, setSort] = useState<Sort>('newest')
  const [currentId, setCurrentId] = useState<string>()
  const [shuffle, setShuffle] = useState(false)
  const [form, setForm] = useState<{ song?: Discovery } | null>(null)
  const [deleting, setDeleting] = useState<Discovery | null>(null)
  const history = useRef<string[]>([])
  const failures = useRef(0)

  // What an assistant or another device added shows on opening the view. Being
  // offline is no reason to complain here.
  useEffect(() => {
    discoveriesSync().catch(() => undefined)
  }, [])
  const refresh = useMutation({ mutationFn: discoveriesSync, onError: showError })
  const importing = useMutation({
    mutationFn: discoveriesImport,
    onSuccess: (result) => {
      if (!result) return
      const skipped = result.skipped > 0 ? ` ${result.skipped.toLocaleString()} skipped.` : ''
      showSuccess(`Imported ${plural(result.imported, 'song')}.${skipped}`)
    },
    onError: showError,
  })
  const exporting = useMutation({
    mutationFn: discoveriesExport,
    onSuccess: (name) => name && showSuccess(`Saved as ${name}.`),
    onError: showError,
  })

  const all = useMemo(() => sorted(list.data ?? [], sort), [list.data, sort])
  const genres = useMemo(() => genresOf(list.data ?? []), [list.data])
  const shown = useMemo(() => all.filter((song) => matches(song, filters)), [all, filters])
  if (!list.data) return <ViewState error={list.error} onRetry={list.refetch} />
  const current = all.find((song) => song.id === currentId)
  const narrow = (change: Partial<Filters>) => setFilters({ ...filters, ...change })

  const play = (song: Discovery) => {
    if (currentId && currentId !== song.id) history.current.push(currentId)
    setCurrentId(song.id)
  }
  /** The nearest shown song before or after the current one, going round. The
      current one may have just left the list, such as by being dismissed. */
  const neighbour = (step: 1 | -1) => {
    const at = all.findIndex((song) => song.id === currentId)
    for (let i = 1; i < all.length; i++) {
      const song = all[(at + step * i + all.length * i) % all.length]!
      if (shown.includes(song)) return song
    }
  }
  const random = () => {
    const others = shown.filter((song) => song.id !== currentId)
    const recent = history.current.slice(-Math.floor(others.length / 2) || others.length)
    const fresh = others.filter((song) => !recent.includes(song.id))
    const from = fresh.length > 0 ? fresh : others
    return from[Math.floor(Math.random() * from.length)]
  }
  const next = () => {
    const song = shuffle ? random() : neighbour(1)
    if (song) play(song)
  }
  const previous = () => {
    const before = shuffle ? history.current.pop() : neighbour(-1)?.id
    if (before) setCurrentId(before)
  }

  return (
    <>
      <div className="flex flex-wrap items-center gap-2 px-6 pb-4">
        <Button onClick={() => setForm({})}>Add a song</Button>
        <Input
          type="search"
          aria-label="Search discoveries"
          placeholder="Search discoveries"
          value={filters.text}
          onChange={(event) => narrow({ text: event.target.value })}
          className="w-60"
        />
        <select
          aria-label="Status"
          value={filters.status}
          onChange={(event) => narrow({ status: event.target.value as Filters['status'] })}
          className={select}
        >
          {STATUSES.map(({ value, label }) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
          <option value="all">All</option>
        </select>
        <select
          aria-label="Genre"
          value={filters.genre}
          onChange={(event) => narrow({ genre: event.target.value })}
          className={cn(select, 'max-w-48')}
        >
          <option value="">All genres</option>
          {genres.map((genre) => (
            <option key={genre}>{genre}</option>
          ))}
        </select>
        <select
          aria-label="Sort"
          value={sort}
          onChange={(event) => setSort(event.target.value as Sort)}
          className={select}
        >
          {Object.entries(SORTS).map(([value, label]) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </select>
        <IconButton
          label="Favorites only"
          icon={MdFavorite}
          pressed={filters.favorites}
          onClick={() => narrow({ favorites: !filters.favorites })}
        />
        <IconButton
          label="Refresh"
          icon={IoRefresh}
          disabled={refresh.isPending}
          onClick={() => refresh.mutate()}
        />
        <ActionMenu
          label="More options"
          actions={[
            {
              label: 'Import songs',
              disabled: importing.isPending,
              onSelect: () => importing.mutate(),
            },
            {
              label: 'Export songs',
              disabled: exporting.isPending || all.length === 0,
              onSelect: () => exporting.mutate(),
            },
          ]}
        />
      </div>
      {current && (
        <DiscoveryPlayer
          key={current.id}
          song={current}
          shuffle={shuffle}
          onShuffle={() => setShuffle(!shuffle)}
          onPrevious={previous}
          onNext={next}
          onPlaying={() => {
            failures.current = 0
          }}
          onUnplayable={() => ++failures.current < MAX_FAILURES}
          onClose={() => setCurrentId(undefined)}
        />
      )}
      {all.length === 0 ? (
        <p className="text-muted px-6">
          Songs you want to listen to again go here. Add one, or import a list.
        </p>
      ) : (
        <>
          <p role="status" className="text-muted px-6 py-2 text-sm">
            {shown.length === all.length
              ? plural(all.length, 'song')
              : `${shown.length.toLocaleString()} of ${plural(all.length, 'song')}`}
          </p>
          <div className="@container">
            <Rows
              songs={shown}
              currentId={currentId}
              onPlay={(song) => {
                failures.current = 0
                play(song)
              }}
              onEdit={(song) => setForm({ song })}
              onDelete={setDeleting}
            />
          </div>
        </>
      )}
      <DiscoveryModal
        open={form !== null}
        song={form?.song}
        genres={genres}
        close={() => setForm(null)}
      />
      <ConfirmModal
        open={deleting !== null}
        onOpenChange={(open) => !open && setDeleting(null)}
        title="Delete this song?"
        description={
          deleting
            ? `“${nameOf(deleting)}” is removed from your discoveries on every device. To keep a record of it, dismiss it instead.`
            : ''
        }
        confirmLabel="Delete"
        onConfirm={() => deleting && run(discoveryDelete(deleting.id))}
      />
    </>
  )
}

export function DiscoveriesView() {
  const allowed = useAccess('discoveries')
  const userId = useSessionStore((state) => state.auth?.user?.userId)
  return (
    <>
      <Header title="Discoveries" />
      {allowed === null ? (
        <ViewState error={null} onRetry={() => undefined} />
      ) : allowed ? (
        <Discoveries key={userId} userId={userId} />
      ) : (
        <GateSplash feature="discoveries" />
      )}
    </>
  )
}

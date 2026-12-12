import { useQuery, type UseQueryResult } from '@tanstack/react-query'
import { useState, type ReactNode } from 'react'
import { cn } from '../components/cn'
import { GateSplash } from '../components/GateSplash'
import { Header } from '../components/Header'
import { TrackTable } from '../components/TrackTable'
import { ViewState } from '../components/ViewState'
import {
  exploreGenre,
  exploreGenres,
  exploreNew,
  explorePopular,
  presetsList,
  type ExploreTracks,
} from '../ipc/explore'
import type { Track } from '../ipc/library'
import type { Source } from '../ipc/sources'
import { useAccess } from '../stores/session'
import { useSources } from '../useSources'

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section aria-label={title} className="pb-6">
      <h2 className="px-6 pb-2 text-xl font-bold">{title}</h2>
      {children}
    </section>
  )
}

function Tracks({ label, tracks }: { label: string; tracks: Track[] }) {
  return (
    <TrackTable
      label={label}
      total={tracks.length}
      trackAt={(i) => tracks[i]}
      scope={{ kind: 'tracks', ids: tracks.map((track) => track.id) }}
    />
  )
}

function Chip({
  pressed,
  onClick,
  children,
}: {
  pressed: boolean
  onClick: () => void
  children: ReactNode
}) {
  return (
    <button
      type="button"
      aria-pressed={pressed}
      onClick={onClick}
      className={cn(
        'rounded-pill px-3 py-1 text-sm font-semibold',
        pressed ? 'bg-accent text-on-accent' : 'bg-elevated hover:opacity-80',
      )}
    >
      {children}
    </button>
  )
}

/** Tracks asked of sources, with a notice for those that did not answer. */
function Answered({
  label,
  query,
  empty,
}: {
  label: string
  query: UseQueryResult<ExploreTracks>
  empty: string
}) {
  if (!query.data) return <ViewState error={query.error} onRetry={query.refetch} />
  const { tracks, unreachable } = query.data
  return (
    <>
      {unreachable.length > 0 && (
        <p className="text-muted px-6 pb-2">{unreachable.join(', ')} can’t be reached right now.</p>
      )}
      {tracks.length > 0 ? (
        <Tracks label={label} tracks={tracks} />
      ) : (
        unreachable.length === 0 && <p className="text-muted px-6">{empty}</p>
      )}
    </>
  )
}

function NewInSources({ sourceId }: { sourceId?: string }) {
  const added = useQuery({
    queryKey: ['explore', 'new', sourceId],
    queryFn: () => exploreNew(sourceId),
  })
  const title = 'New in your sources'
  return (
    <Section title={title}>
      {!added.data ? (
        <ViewState error={added.error} onRetry={added.refetch} />
      ) : added.data.length === 0 ? (
        <p className="text-muted px-6">Music from your catalog sources shows up here.</p>
      ) : (
        <Tracks label={title} tracks={added.data} />
      )}
    </Section>
  )
}

function Popular({ preset }: { preset: Source }) {
  const popular = useQuery({
    queryKey: ['explore', 'popular', preset.id],
    queryFn: () => explorePopular(preset.id),
    enabled: preset.status === 'online',
  })
  const title = `Popular on ${preset.name}`
  return (
    <Section title={title}>
      {preset.status === 'online' ? (
        <Answered label={title} query={popular} empty="Nothing to show yet." />
      ) : (
        <p className="text-muted px-6">{preset.message}</p>
      )}
    </Section>
  )
}

function GenreTracks({ genre, sourceId }: { genre: string; sourceId?: string }) {
  const found = useQuery({
    queryKey: ['explore', 'genre', genre, sourceId],
    queryFn: () => exploreGenre(genre, sourceId),
  })
  return <Answered label={`${genre} tracks`} query={found} empty={`No ${genre} tracks.`} />
}

function Genres({ sourceId }: { sourceId?: string }) {
  const genres = useQuery({
    queryKey: ['explore', 'genres', sourceId],
    queryFn: () => exploreGenres(sourceId),
  })
  const [chosen, setChosen] = useState<string>()
  const genre = chosen !== undefined && genres.data?.includes(chosen) ? chosen : undefined
  return (
    <Section title="Browse by genre">
      {!genres.data ? (
        <ViewState error={genres.error} onRetry={genres.refetch} />
      ) : (
        <div role="group" aria-label="Genres" className="flex flex-wrap gap-2 px-6 pb-3">
          {genres.data.map((name) => (
            <Chip
              key={name}
              pressed={name === genre}
              onClick={() => setChosen(name === genre ? undefined : name)}
            >
              {name}
            </Chip>
          ))}
        </div>
      )}
      {genre !== undefined && <GenreTracks key={genre} genre={genre} sourceId={sourceId} />}
    </Section>
  )
}

function Explore() {
  const sources = useSources()
  const presets = useQuery({ queryKey: ['presets'], queryFn: presetsList })
  const [filter, setFilter] = useState<string>()
  if (!sources.data || !presets.data) {
    return (
      <ViewState
        error={sources.error ?? presets.error}
        onRetry={() => Promise.all([sources.refetch(), presets.refetch()])}
      />
    )
  }
  const shown = presets.data.filter((preset) => preset.enabled)
  const all = [...sources.data, ...shown]
  // A source can be removed or hidden while it is the filter.
  const sourceId = all.some((source) => source.id === filter) ? filter : undefined
  const preset = shown.find((candidate) => candidate.id === sourceId)

  return (
    <>
      <div role="group" aria-label="Filter by source" className="flex flex-wrap gap-2 px-6 pb-4">
        <Chip pressed={!sourceId} onClick={() => setFilter(undefined)}>
          All sources
        </Chip>
        {all.map((source) => (
          <Chip
            key={source.id}
            pressed={source.id === sourceId}
            onClick={() => setFilter(source.id)}
          >
            {source.name}
          </Chip>
        ))}
      </div>
      {!preset && <NewInSources sourceId={sourceId} />}
      {shown
        .filter((candidate) => !sourceId || candidate.id === sourceId)
        .map((candidate) => (
          <Popular key={candidate.id} preset={candidate} />
        ))}
      <Genres sourceId={sourceId} />
    </>
  )
}

export function ExploreView() {
  const allowed = useAccess('explore')
  return (
    <>
      <Header title="Explore" />
      {allowed === null ? (
        <ViewState error={null} onRetry={() => undefined} />
      ) : allowed ? (
        <Explore />
      ) : (
        <GateSplash feature="explore" />
      )}
    </>
  )
}

import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { useSearchParams } from 'react-router'
import { Header } from '../components/Header'
import { Input } from '../components/Input'
import { LibraryPage } from '../components/LibraryPage'
import { TrackTable } from '../components/TrackTable'
import { ViewState } from '../components/ViewState'
import { useDebounce } from '../hooks/useDebounce'
import { search, type SearchScope, type Track } from '../ipc/library'
import { useAccess } from '../stores/session'
import { useSearchStore } from '../stores/search'

/** One group of results, with what is still awaited or could not be had. */
function Group({
  title,
  tracks,
  searching = [],
  failed = [],
}: {
  title: string
  tracks: Track[]
  searching?: string[]
  failed?: string[]
}) {
  if (tracks.length === 0 && searching.length === 0 && failed.length === 0) return null
  const label = `${title} results`
  return (
    <section aria-label={label} className="pb-4">
      <h2 className="px-6 pb-2 text-xl font-bold">{title}</h2>
      {tracks.length > 0 && (
        <TrackTable
          label={label}
          total={tracks.length}
          trackAt={(i) => tracks[i]}
          scope={{ kind: 'tracks', ids: tracks.map((track) => track.id) }}
        />
      )}
      {searching.length > 0 && (
        <p role="status" className="text-muted px-6">
          Searching {searching.join(', ')}…
        </p>
      )}
      {failed.length > 0 && <p className="text-muted px-6">Couldn’t search {failed.join(', ')}.</p>}
    </section>
  )
}

function Results({ query, scopes }: { query: string; scopes: SearchScope[] }) {
  const results = useQuery({
    queryKey: ['search', query, scopes.join()],
    queryFn: () => search(query, scopes),
    placeholderData: keepPreviousData,
    enabled: query !== '',
  })
  const answers = useSearchStore((state) => state.answers[query])
  if (query === '') {
    return <p className="text-muted px-6">Search by title, artist, album or genre.</p>
  }
  if (!results.data) return <ViewState error={results.error} onRetry={results.refetch} />
  const { library, catalog } = results.data
  // Which sources the results on screen are waiting for, not an earlier query's.
  const asked = results.isPlaceholderData ? [] : results.data.remote

  const from = (origin: 'catalog' | 'preset', local: Track[] = []) => {
    const sources = asked.filter((source) => source.origin === origin)
    const tracks = new Map(local.map((track) => [track.id, track]))
    for (const { sourceId } of sources) {
      for (const track of answers?.[sourceId]?.tracks ?? []) tracks.set(track.id, track)
    }
    return {
      tracks: [...tracks.values()],
      searching: sources.filter((s) => !answers?.[s.sourceId]).map((s) => s.name),
      failed: sources.filter((s) => answers?.[s.sourceId]?.failed).map((s) => s.name),
    }
  }
  const catalogGroup = from('catalog', catalog)
  const presetGroup = from('preset')
  const nothing =
    !results.isPlaceholderData &&
    [library, catalogGroup.tracks, presetGroup.tracks].every((tracks) => tracks.length === 0) &&
    catalogGroup.searching.length + presetGroup.searching.length === 0

  return (
    <>
      {nothing && (
        <p role="status" className="text-muted px-6 pb-4">
          No results for “{query}”. Try fewer or shorter words
          {scopes.includes('preset') && ', or show more preset sources in Settings'}.
        </p>
      )}
      <Group title="Library" tracks={library} />
      <Group title="Catalog sources" {...catalogGroup} />
      <Group title="Preset sources" {...presetGroup} />
    </>
  )
}

export function SearchView() {
  // The query lives in the URL, so Back returns to the results.
  const [params, setParams] = useSearchParams()
  const text = params.get('q') ?? ''
  const query = useDebounce(text.trim(), 250)
  const catalog = useAccess('catalog_sources')
  const preset = useAccess('explore')
  const scopes: SearchScope[] = ['library']
  if (catalog) scopes.push('catalog')
  if (preset) scopes.push('preset')

  return (
    <>
      <Header title="Search">
        <Input
          type="search"
          aria-label="Search your music"
          placeholder="What do you want to listen to?"
          className="max-w-md"
          autoFocus
          value={text}
          onChange={(event) =>
            setParams(event.target.value ? { q: event.target.value } : {}, { replace: true })
          }
        />
      </Header>
      <LibraryPage beyondFolders={scopes.length > 1}>
        <Results query={query} scopes={scopes} />
      </LibraryPage>
    </>
  )
}

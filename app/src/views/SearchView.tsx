import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { useSearchParams } from 'react-router'
import { Header } from '../components/Header'
import { Input } from '../components/Input'
import { LibraryPage } from '../components/LibraryPage'
import { TrackTable } from '../components/TrackTable'
import { ViewState } from '../components/ViewState'
import { useDebounce } from '../hooks/useDebounce'
import { search } from '../ipc/library'

function Results({ query }: { query: string }) {
  const results = useQuery({
    queryKey: ['search', query],
    queryFn: () => search(query),
    placeholderData: keepPreviousData,
    enabled: query !== '',
  })
  if (query === '') {
    return <p className="text-muted px-6">Search by title, artist, album or genre.</p>
  }
  if (!results.data) return <ViewState error={results.error} onRetry={results.refetch} />
  const tracks = results.data.library
  return tracks.length === 0 ? (
    <p role="status" className="text-muted px-6">
      No results for “{query}”. Try fewer or shorter words.
    </p>
  ) : (
    <section aria-label="Library results">
      <h2 className="px-6 pb-2 text-xl font-bold">Library</h2>
      <TrackTable
        label="Library results"
        total={tracks.length}
        trackAt={(i) => tracks[i]}
        scope={{ kind: 'tracks', ids: tracks.map((track) => track.id) }}
      />
    </section>
  )
}

export function SearchView() {
  // The query lives in the URL, so Back returns to the results.
  const [params, setParams] = useSearchParams()
  const text = params.get('q') ?? ''
  const query = useDebounce(text.trim(), 250)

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
      <LibraryPage>
        <Results query={query} />
      </LibraryPage>
    </>
  )
}

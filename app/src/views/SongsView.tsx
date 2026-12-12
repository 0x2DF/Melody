import { useState } from 'react'
import { Header } from '../components/Header'
import { Input } from '../components/Input'
import { LibraryPage } from '../components/LibraryPage'
import { ScopeActions } from '../components/ScopeActions'
import { TrackTable } from '../components/TrackTable'
import { ViewState } from '../components/ViewState'
import { plural } from '../format'
import { useDebounce } from '../hooks/useDebounce'
import { useTrackPages } from '../hooks/useTrackPages'
import type { TrackSort } from '../ipc/library'

function Songs() {
  const [filter, setFilter] = useState('')
  const [order, setOrder] = useState<{ sort: TrackSort; descending: boolean }>({
    sort: 'title',
    descending: false,
  })
  const query = { ...order, filter: useDebounce(filter, 250) }
  const { total, trackAt, onRange, error, retry } = useTrackPages(query)
  const onSort = (sort: TrackSort) =>
    setOrder((current) => ({
      sort,
      descending: current.sort === sort && !current.descending,
    }))

  return (
    <>
      <div className="flex items-center gap-4 px-6 pb-2">
        <Input
          aria-label="Filter songs"
          placeholder="Filter"
          className="max-w-xs"
          value={filter}
          onChange={(event) => setFilter(event.target.value)}
        />
        <p className="text-muted flex-1 text-sm">{total !== undefined && plural(total, 'song')}</p>
        <ScopeActions scope={{ kind: 'library', query }} />
      </div>
      {total === undefined ? (
        <ViewState error={error} onRetry={retry} />
      ) : total === 0 ? (
        <p className="text-muted px-6">
          {query.filter ? `No songs match “${query.filter}”.` : 'No songs yet.'}
        </p>
      ) : (
        <TrackTable
          label="Songs"
          total={total}
          trackAt={trackAt}
          scope={{ kind: 'library', query }}
          onRange={onRange}
          sorting={{ ...order, onSort }}
        />
      )}
    </>
  )
}

export function SongsView() {
  return (
    <>
      <Header title="Songs" />
      <LibraryPage>
        <Songs />
      </LibraryPage>
    </>
  )
}

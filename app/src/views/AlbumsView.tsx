import { useState } from 'react'
import { CardGrid } from '../components/CardGrid'
import { Header } from '../components/Header'
import { Input } from '../components/Input'
import { LibraryPage } from '../components/LibraryPage'
import { ScopeActions } from '../components/ScopeActions'
import { ViewState } from '../components/ViewState'
import { fold, plural } from '../format'
import type { Album } from '../ipc/library'
import { useAlbums } from '../useLibrary'
import { albumCard } from './albumCard'

const SORTS = {
  // The core already orders by name.
  name: undefined,
  artist: (a: Album, b: Album) => a.artist.localeCompare(b.artist),
  year: (a: Album, b: Album) => (b.year ?? 0) - (a.year ?? 0),
}

function Albums() {
  const albums = useAlbums()
  const [filter, setFilter] = useState('')
  const [sort, setSort] = useState<keyof typeof SORTS>('name')
  if (!albums.data) return <ViewState error={albums.error} onRetry={albums.refetch} />

  const words = fold(filter).split(/\s+/)
  const shown = albums.data.filter((album) => {
    const text = fold(`${album.name} ${album.artist}`)
    return words.every((word) => text.includes(word))
  })
  const compare = SORTS[sort]
  const ordered = compare ? [...shown].sort(compare) : shown

  return (
    <>
      <div className="flex items-center gap-4 px-6 pb-4">
        <Input
          aria-label="Filter albums"
          placeholder="Filter"
          className="max-w-xs"
          value={filter}
          onChange={(event) => setFilter(event.target.value)}
        />
        <label className="text-muted flex items-center gap-2 text-sm">
          Sort by
          <select
            className="bg-elevated text-fg rounded-md px-2 py-1"
            value={sort}
            onChange={(event) => setSort(event.target.value as keyof typeof SORTS)}
          >
            <option value="name">Name</option>
            <option value="artist">Artist</option>
            <option value="year">Newest</option>
          </select>
        </label>
        <p className="text-muted flex-1 text-sm">{plural(ordered.length, 'album')}</p>
        <ScopeActions scope={{ kind: 'library', query: {} }} shuffleLabel="Shuffle all" />
      </div>
      {ordered.length === 0 && (
        <p className="text-muted px-6">
          {filter ? `No albums match “${filter}”.` : 'No albums yet.'}
        </p>
      )}
      <CardGrid label="Albums" cards={ordered.map(albumCard)} />
    </>
  )
}

export function AlbumsView() {
  return (
    <>
      <Header title="Albums" />
      <LibraryPage>
        <Albums />
      </LibraryPage>
    </>
  )
}

import { useState } from 'react'
import { CardGrid } from '../components/CardGrid'
import { Header } from '../components/Header'
import { Input } from '../components/Input'
import { LibraryPage } from '../components/LibraryPage'
import { ScopeActions } from '../components/ScopeActions'
import { ViewState } from '../components/ViewState'
import { fold, plural } from '../format'
import type { Artist } from '../ipc/library'
import { useArtists } from '../useLibrary'

const SORTS = {
  // The core already orders by name.
  name: undefined,
  albums: (a: Artist, b: Artist) => b.albumCount - a.albumCount,
  songs: (a: Artist, b: Artist) => b.trackCount - a.trackCount,
}

function Artists() {
  const artists = useArtists()
  const [filter, setFilter] = useState('')
  const [sort, setSort] = useState<keyof typeof SORTS>('name')
  if (!artists.data) return <ViewState error={artists.error} onRetry={artists.refetch} />

  const wanted = fold(filter)
  const shown = artists.data.filter((artist) => fold(artist.name).includes(wanted))
  const compare = SORTS[sort]
  const cards = (compare ? [...shown].sort(compare) : shown).map((artist) => ({
    id: artist.id,
    to: `/artist/${artist.id}`,
    title: artist.name,
    subtitle: `${plural(artist.albumCount, 'album')} · ${plural(artist.trackCount, 'song')}`,
    artworkId: artist.artworkId,
    scope: { kind: 'artist' as const, id: artist.id },
  }))

  return (
    <>
      <div className="flex items-center gap-4 px-6 pb-4">
        <Input
          aria-label="Filter artists"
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
            <option value="albums">Most albums</option>
            <option value="songs">Most songs</option>
          </select>
        </label>
        <p className="text-muted flex-1 text-sm">{plural(cards.length, 'artist')}</p>
        <ScopeActions scope={{ kind: 'library', query: {} }} shuffleLabel="Shuffle all" />
      </div>
      {cards.length === 0 && (
        <p className="text-muted px-6">
          {filter ? `No artists match “${filter}”.` : 'No artists yet.'}
        </p>
      )}
      <CardGrid label="Artists" cards={cards} kind="artist" />
    </>
  )
}

export function ArtistsView() {
  return (
    <>
      <Header title="Artists" />
      <LibraryPage>
        <Artists />
      </LibraryPage>
    </>
  )
}

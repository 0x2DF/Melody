import { useParams } from 'react-router'
import { Artwork } from '../components/Artwork'
import { CardGrid } from '../components/CardGrid'
import { Header } from '../components/Header'
import { LibraryPage } from '../components/LibraryPage'
import { ScopeActions } from '../components/ScopeActions'
import { TrackTable } from '../components/TrackTable'
import { ViewState } from '../components/ViewState'
import { plural } from '../format'
import { useTrackPages } from '../hooks/useTrackPages'
import { useAlbums } from '../useLibrary'
import { albumCard } from './albumCard'

function ArtistTracks({ artistId }: { artistId: string }) {
  const { total, trackAt, onRange, error, retry } = useTrackPages({ artistId, sort: 'album' })
  return total === undefined ? (
    <ViewState error={error} onRetry={retry} />
  ) : (
    <TrackTable
      label="Songs"
      total={total}
      trackAt={trackAt}
      scope={{ kind: 'library', query: { artistId, sort: 'album' } }}
      onRange={onRange}
    />
  )
}

export function ArtistView() {
  const { id = '' } = useParams()
  const albums = useAlbums({ artistId: id })
  const own = albums.data?.filter((album) => album.artistId === id) ?? []
  const cover = own.find((album) => album.artworkId)
  const songs = own.reduce((sum, album) => sum + album.trackCount, 0)

  return (
    <>
      <Header
        title={own[0]?.artist ?? 'Artist'}
        color={cover?.color}
        artwork={
          own.length > 0 && (
            <Artwork id={cover?.artworkId} size={300} kind="artist" className="w-40" />
          )
        }
      >
        {own.length > 0 && (
          <p>
            {plural(own.length, 'album')} · {plural(songs, 'song')}
          </p>
        )}
      </Header>
      <LibraryPage beyondFolders>
        {!albums.data ? (
          <ViewState error={albums.error} onRetry={albums.refetch} />
        ) : own.length === 0 ? (
          <p className="text-muted px-6">This artist is no longer in your library.</p>
        ) : (
          <>
            <div className="px-6 pb-4">
              <ScopeActions scope={{ kind: 'artist', id }} play />
            </div>
            <h2 className="px-6 pb-2 text-xl font-bold">Albums</h2>
            <CardGrid label="Albums" cards={own.map(albumCard)} />
            <h2 className="px-6 pb-2 text-xl font-bold">Songs</h2>
            <ArtistTracks key={id} artistId={id} />
          </>
        )}
      </LibraryPage>
    </>
  )
}

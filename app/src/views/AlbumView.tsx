import { Link, useParams } from 'react-router'
import { Artwork } from '../components/Artwork'
import { Header } from '../components/Header'
import { LibraryPage } from '../components/LibraryPage'
import { useOfflineActions } from '../components/offline'
import { ScopeActions } from '../components/ScopeActions'
import { TrackTable } from '../components/TrackTable'
import { ViewState } from '../components/ViewState'
import { formatDuration, plural } from '../format'
import { useTrackPages } from '../hooks/useTrackPages'
import { useAlbums } from '../useLibrary'

function AlbumTracks({ albumId }: { albumId: string }) {
  const { total, trackAt, onRange, error, retry } = useTrackPages({ albumId, sort: 'album' })
  return total === undefined ? (
    <ViewState error={error} onRetry={retry} />
  ) : (
    <TrackTable
      label="Tracks"
      total={total}
      trackAt={trackAt}
      scope={{ kind: 'library', query: { albumId, sort: 'album' } }}
      onRange={onRange}
      variant="album"
    />
  )
}

function AlbumActions({ id }: { id: string }) {
  const offline = useOfflineActions()
  const { total = 0, trackAt } = useTrackPages({ albumId: id, sort: 'album' })
  const remote = Array.from({ length: total }, (_, index) => trackAt(index)).some(
    (track) => track && track.origin !== 'library',
  )
  return (
    <ScopeActions
      scope={{ kind: 'album', id }}
      play
      extraActions={offline({ kind: 'album', id }, remote)}
    />
  )
}

export function AlbumView() {
  const { id = '' } = useParams()
  const albums = useAlbums({ albumId: id })
  const album = albums.data?.find((found) => found.id === id)

  return (
    <>
      <Header
        title={album?.name ?? 'Album'}
        color={album?.color}
        artwork={album && <Artwork id={album.artworkId} size={300} className="w-40" />}
      >
        {album && (
          <p>
            <Link to={`/artist/${album.artistId}`} className="font-bold hover:underline">
              {album.artist}
            </Link>
            {album.year ? ` · ${album.year}` : ''} · {plural(album.trackCount, 'song')} ·{' '}
            {formatDuration(album.durationMs)}
          </p>
        )}
      </Header>
      <LibraryPage beyondFolders>
        {!albums.data ? (
          <ViewState error={albums.error} onRetry={albums.refetch} />
        ) : !album ? (
          <p className="text-muted px-6">This album is no longer in your library.</p>
        ) : (
          <>
            <div className="px-6 pb-2">
              <AlbumActions key={id} id={id} />
            </div>
            <AlbumTracks key={id} albumId={id} />
          </>
        )}
      </LibraryPage>
    </>
  )
}

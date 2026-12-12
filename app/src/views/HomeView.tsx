import { IoHeart, IoTrendingUp } from 'react-icons/io5'
import { Link } from 'react-router'
import { CardItem } from '../components/CardGrid'
import { Header } from '../components/Header'
import { LibraryPage } from '../components/LibraryPage'
import { TrackTable } from '../components/TrackTable'
import { ViewState } from '../components/ViewState'
import { plural } from '../format'
import { useRecentAlbums, useRecentPlays } from '../useLibrary'
import { usePlaylists } from '../usePlaylists'
import { albumCard } from './albumCard'

const heading = 'px-6 pb-2 text-xl font-bold'
const note = 'text-muted px-6'

/** Favorites and 100 Most Played. */
function Shortcuts() {
  const playlists = usePlaylists()
  if (!playlists.data) return <ViewState error={playlists.error} onRetry={playlists.refetch} />
  return (
    <ul aria-label="Shortcuts" className="grid gap-4 px-6 pb-6 sm:grid-cols-2">
      {playlists.data
        .filter((playlist) => playlist.kind !== 'user')
        .map((playlist) => {
          const Icon = playlist.kind === 'favorites' ? IoHeart : IoTrendingUp
          return (
            <li key={playlist.id}>
              <Link
                to={`/playlist/${playlist.id}`}
                className="bg-elevated flex items-center gap-4 rounded-md p-4 hover:opacity-80"
              >
                <Icon size={28} className="text-accent shrink-0" aria-hidden />
                <span className="min-w-0">
                  <span className="block truncate font-bold">{playlist.name}</span>
                  <span className="text-muted block text-sm">
                    {plural(playlist.entryCount, 'song')}
                  </span>
                </span>
              </Link>
            </li>
          )
        })}
    </ul>
  )
}

function RecentlyPlayed() {
  const plays = useRecentPlays()
  const tracks = plays.data
  return (
    <section aria-label="Recently played" className="pb-4">
      <h2 className={heading}>Recently played</h2>
      {!tracks ? (
        <ViewState error={plays.error} onRetry={plays.refetch} />
      ) : tracks.length === 0 ? (
        <p className={note}>Songs you listen to show up here.</p>
      ) : (
        <TrackTable
          label="Recently played"
          total={tracks.length}
          trackAt={(index) => tracks[index]}
          scope={{ kind: 'tracks', ids: tracks.map((track) => track.id) }}
        />
      )}
    </section>
  )
}

function RecentlyAdded() {
  const albums = useRecentAlbums()
  return (
    <section aria-label="Recently added" className="pb-4">
      <h2 className={heading}>Recently added</h2>
      {!albums.data ? (
        <ViewState error={albums.error} onRetry={albums.refetch} />
      ) : albums.data.length === 0 ? (
        <p className={note}>Music found in your folders shows up here.</p>
      ) : (
        <div
          role="list"
          aria-label="Recently added albums"
          className="grid grid-cols-[repeat(auto-fill,minmax(180px,1fr))] gap-4 px-6"
        >
          {albums.data.map((album) => (
            <CardItem key={album.id} card={albumCard(album)} />
          ))}
        </div>
      )}
    </section>
  )
}

export function HomeView() {
  return (
    <>
      <Header title="Home" />
      <LibraryPage>
        <Shortcuts />
        <RecentlyPlayed />
        <RecentlyAdded />
      </LibraryPage>
    </>
  )
}

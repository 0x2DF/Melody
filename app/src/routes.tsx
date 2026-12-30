import type { RouteObject } from 'react-router'
import { Layout } from './components/Layout'
import { MiniPlayer } from './components/MiniPlayer'
import type { Feature } from './ipc/auth'
import { AlbumsView } from './views/AlbumsView'
import { AlbumView } from './views/AlbumView'
import { ArtistsView } from './views/ArtistsView'
import { ArtistView } from './views/ArtistView'
import { PlaylistsView } from './views/PlaylistsView'
import { PlaylistView } from './views/PlaylistView'
import { DiscoveriesView } from './views/DiscoveriesView'
import { ExploreView } from './views/ExploreView'
import { FoldersView } from './views/FoldersView'
import { GatedView } from './views/GatedView'
import { HomeView } from './views/HomeView'
import { ScanReportView } from './views/ScanReportView'
import { SearchView } from './views/SearchView'
import { SettingsView } from './views/SettingsView'
import { SongsView } from './views/SongsView'
import { ViewPlaceholder } from './views/ViewPlaceholder'

const gated = (title: string, feature: Feature) => (
  <GatedView key={feature} title={title} feature={feature} />
)

/** The views in SDS §4.4 that are pages; the rest are overlays. */
export const VIEWS = [
  { path: '/', title: 'Home', element: <HomeView /> },
  { path: '/search', title: 'Search', element: <SearchView /> },
  { path: '/library/songs', title: 'Songs', element: <SongsView /> },
  { path: '/library/albums', title: 'Albums', element: <AlbumsView /> },
  { path: '/library/artists', title: 'Artists', element: <ArtistsView /> },
  { path: '/library/playlists', title: 'Playlists', element: <PlaylistsView /> },
  { path: '/library/folders', title: 'Folders', element: <FoldersView /> },
  { path: '/library/folders/report', title: 'Scan report', element: <ScanReportView /> },
  { path: '/album/:id', title: 'Album', element: <AlbumView /> },
  { path: '/artist/:id', title: 'Artist', element: <ArtistView /> },
  { path: '/playlist/:id', title: 'Playlist', element: <PlaylistView /> },
  { path: '/explore', title: 'Explore', element: <ExploreView /> },
  { path: '/discoveries', title: 'Discoveries', element: <DiscoveriesView /> },
  { path: '/radio', title: 'Radio', element: gated('Radio', 'radio') },
  { path: '/jam', title: 'Jam', element: gated('Jam', 'jam') },
  { path: '/settings', title: 'Settings', element: <SettingsView /> },
]

export const routes: RouteObject[] = [
  // The mini player is a window of its own, without the main window's layout.
  { path: '/mini', element: <MiniPlayer /> },
  {
    element: <Layout />,
    children: [
      ...VIEWS.map(({ path, element }) => ({ path, element })),
      { path: '*', element: <ViewPlaceholder title="Page not found" /> },
    ],
  },
]

import type { RouteObject } from 'react-router'
import { Layout } from './components/Layout'
import { AlbumsView } from './views/AlbumsView'
import { AlbumView } from './views/AlbumView'
import { ArtistsView } from './views/ArtistsView'
import { ArtistView } from './views/ArtistView'
import { FoldersView } from './views/FoldersView'
import { ScanReportView } from './views/ScanReportView'
import { SearchView } from './views/SearchView'
import { SongsView } from './views/SongsView'
import { ViewPlaceholder } from './views/ViewPlaceholder'

const placeholder = (title: string) => <ViewPlaceholder key={title} title={title} />

/** Every view in SDS §4.4. */
export const VIEWS = [
  { path: '/', title: 'Home', element: placeholder('Home') },
  { path: '/search', title: 'Search', element: <SearchView /> },
  { path: '/library/songs', title: 'Songs', element: <SongsView /> },
  { path: '/library/albums', title: 'Albums', element: <AlbumsView /> },
  { path: '/library/artists', title: 'Artists', element: <ArtistsView /> },
  { path: '/library/folders', title: 'Folders', element: <FoldersView /> },
  { path: '/library/folders/report', title: 'Scan report', element: <ScanReportView /> },
  { path: '/album/:id', title: 'Album', element: <AlbumView /> },
  { path: '/artist/:id', title: 'Artist', element: <ArtistView /> },
  { path: '/playlist/:id', title: 'Playlist', element: placeholder('Playlist') },
  { path: '/explore', title: 'Explore', element: placeholder('Explore') },
  { path: '/radio', title: 'Radio', element: placeholder('Radio') },
  { path: '/jam', title: 'Jam', element: placeholder('Jam') },
  { path: '/settings', title: 'Settings', element: placeholder('Settings') },
  { path: '/now-playing', title: 'Now playing', element: placeholder('Now playing') },
  { path: '/queue', title: 'Queue', element: placeholder('Queue') },
]

export const routes: RouteObject[] = [
  {
    element: <Layout />,
    children: [
      ...VIEWS.map(({ path, element }) => ({ path, element })),
      { path: '*', element: <ViewPlaceholder title="Page not found" /> },
    ],
  },
]

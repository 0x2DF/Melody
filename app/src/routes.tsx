import type { RouteObject } from 'react-router'
import { Layout } from './components/Layout'
import { ViewPlaceholder } from './views/ViewPlaceholder'

/** Every view in SDS §4.4. */
export const VIEWS = [
  { path: '/', title: 'Home' },
  { path: '/search', title: 'Search' },
  { path: '/library/songs', title: 'Songs' },
  { path: '/library/albums', title: 'Albums' },
  { path: '/library/artists', title: 'Artists' },
  { path: '/library/folders', title: 'Folders' },
  { path: '/album/:id', title: 'Album' },
  { path: '/artist/:id', title: 'Artist' },
  { path: '/playlist/:id', title: 'Playlist' },
  { path: '/explore', title: 'Explore' },
  { path: '/radio', title: 'Radio' },
  { path: '/jam', title: 'Jam' },
  { path: '/settings', title: 'Settings' },
  { path: '/now-playing', title: 'Now playing' },
  { path: '/queue', title: 'Queue' },
]

export const routes: RouteObject[] = [
  {
    element: <Layout />,
    children: [
      ...VIEWS.map(({ path, title }) => ({
        path,
        element: <ViewPlaceholder key={path} title={title} />,
      })),
      { path: '*', element: <ViewPlaceholder title="Page not found" /> },
    ],
  },
]

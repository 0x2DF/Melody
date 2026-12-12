import { IoAdd } from 'react-icons/io5'
import { MdLibraryMusic } from 'react-icons/md'
import { NavLink } from 'react-router'
import { useUiStore } from '../stores/ui'
import { usePlaylists } from '../usePlaylists'
import { cn } from './cn'
import { IconButton } from './IconButton'

const CHIPS = [
  { label: 'Playlists', to: '/library/playlists' },
  { label: 'Albums', to: '/library/albums' },
  { label: 'Artists', to: '/library/artists' },
  { label: 'Songs', to: '/library/songs' },
  { label: 'Folders', to: '/library/folders' },
]

const chip = 'rounded-full bg-elevated px-3 py-1 text-sm'

export function Library({ collapsed }: { collapsed: boolean }) {
  const playlists = usePlaylists().data
  const setDialog = useUiStore((state) => state.setPlaylistDialog)
  return (
    <section aria-label="Library" className="flex flex-col gap-3 px-3 py-2">
      <div className="flex items-center justify-between">
        <h2 className="text-muted flex items-center gap-4 font-medium">
          <MdLibraryMusic size={24} aria-hidden />
          <span className={collapsed ? 'sr-only' : ''}>Library</span>
        </h2>
        {!collapsed && (
          <IconButton label="Create playlist" icon={IoAdd} onClick={() => setDialog({})} />
        )}
      </div>
      {!collapsed && (
        <>
          <nav aria-label="Library views" className="flex flex-wrap gap-2">
            {CHIPS.map(({ label, to }) => (
              <NavLink
                key={to}
                to={to}
                className={cn(
                  chip,
                  'hover:opacity-80 aria-[current=page]:bg-fg aria-[current=page]:text-window',
                )}
              >
                {label}
              </NavLink>
            ))}
          </nav>
          <ul aria-label="Playlists" className="flex flex-col">
            {playlists?.map((playlist) => (
              <li key={playlist.id}>
                <NavLink
                  to={`/playlist/${playlist.id}`}
                  className="hover:bg-hover aria-[current=page]:text-accent block truncate rounded-md px-2 py-1 text-sm"
                >
                  {playlist.name}
                </NavLink>
              </li>
            ))}
          </ul>
        </>
      )}
    </section>
  )
}

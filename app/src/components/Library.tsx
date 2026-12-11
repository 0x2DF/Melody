import { MdLibraryMusic } from 'react-icons/md'
import { NavLink } from 'react-router'
import { cn } from './cn'

const CHIPS = [
  { label: 'Albums', to: '/library/albums' },
  { label: 'Artists', to: '/library/artists' },
  { label: 'Songs', to: '/library/songs' },
  { label: 'Folders', to: '/library/folders' },
]

const chip = 'rounded-full bg-elevated px-3 py-1 text-sm'

export function Library({ collapsed }: { collapsed: boolean }) {
  return (
    <section aria-label="Library" className="flex flex-col gap-3 px-3 py-2">
      <h2 className="text-muted flex items-center gap-4 font-medium">
        <MdLibraryMusic size={24} aria-hidden />
        <span className={collapsed ? 'sr-only' : ''}>Library</span>
      </h2>
      {!collapsed && (
        <>
          <nav aria-label="Library views" className="flex flex-wrap gap-2">
            <button type="button" disabled className={cn(chip, 'opacity-50')}>
              Playlists
            </button>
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
          <p className="text-muted text-sm">No playlists yet.</p>
        </>
      )}
    </section>
  )
}

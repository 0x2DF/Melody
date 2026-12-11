import { MdLibraryMusic } from 'react-icons/md'

export function Library({ collapsed }: { collapsed: boolean }) {
  return (
    <section aria-label="Library" className="flex flex-col gap-3 px-3 py-2">
      <h2 className="text-muted flex items-center gap-4 font-medium">
        <MdLibraryMusic size={24} aria-hidden />
        <span className={collapsed ? 'sr-only' : ''}>Library</span>
      </h2>
      {!collapsed && <p className="text-muted text-sm">Your library is empty.</p>}
    </section>
  )
}

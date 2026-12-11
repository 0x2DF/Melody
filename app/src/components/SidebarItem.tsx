import type { IconType } from 'react-icons'
import { NavLink } from 'react-router'
import { cn } from './cn'
import { Tooltip } from './Tooltip'

interface Props {
  icon: IconType
  label: string
  route: string
  collapsed: boolean
}

export function SidebarItem({ icon: Icon, label, route, collapsed }: Props) {
  // `className` must be a string: the tooltip trigger merges it as one.
  const link = (
    <NavLink
      to={route}
      end={route === '/'}
      aria-label={collapsed ? label : undefined}
      className={cn(
        'text-muted hover:text-fg aria-[current=page]:text-fg flex items-center gap-4 rounded-md px-3 py-2 font-medium transition',
        collapsed && 'justify-center px-0',
      )}
    >
      <Icon size={24} aria-hidden />
      {!collapsed && <span className="truncate">{label}</span>}
    </NavLink>
  )
  return collapsed ? (
    <Tooltip content={label} side="right">
      {link}
    </Tooltip>
  ) : (
    link
  )
}

import { IoSettingsSharp } from 'react-icons/io5'
import { TbLayoutSidebarLeftCollapse, TbLayoutSidebarLeftExpand } from 'react-icons/tb'
import { NAV } from '../nav'
import { useSetSetting, useSettings } from '../useSettings'
import { Box } from './Box'
import { cn } from './cn'
import { Library } from './Library'
import { OfflineIndicator } from './OfflineIndicator'
import { SidebarProfile } from './Profile'
import { ScanProgress } from './ScanProgress'
import { SidebarItem } from './SidebarItem'

export function Sidebar() {
  const collapsed = useSettings().data?.['ui.sidebarCollapsed'] ?? false
  const setCollapsed = useSetSetting('ui.sidebarCollapsed')
  const toggleLabel = collapsed ? 'Expand sidebar' : 'Collapse sidebar'
  const ToggleIcon = collapsed ? TbLayoutSidebarLeftExpand : TbLayoutSidebarLeftCollapse

  return (
    <aside className={cn('flex shrink-0 flex-col gap-2', collapsed ? 'w-18' : 'w-72')}>
      <Box className="p-2">
        <nav aria-label="Main">
          {NAV.map((item) => (
            <SidebarItem key={item.id} {...item} collapsed={collapsed} />
          ))}
        </nav>
      </Box>
      <Box className="min-h-0 flex-1 overflow-y-auto p-2">
        <Library collapsed={collapsed} />
      </Box>
      <ScanProgress compact={collapsed} />
      <Box className="p-2">
        <OfflineIndicator compact={collapsed} />
        <SidebarProfile collapsed={collapsed} />
        <div className={cn('flex items-center gap-2', collapsed && 'flex-col')}>
          <div className="flex-1">
            <SidebarItem
              icon={IoSettingsSharp}
              label="Settings"
              route="/settings"
              collapsed={collapsed}
            />
          </div>
          <button
            type="button"
            aria-label={toggleLabel}
            title={toggleLabel}
            onClick={() => setCollapsed.mutate(!collapsed)}
            className="text-muted hover:text-fg rounded-md p-2"
          >
            <ToggleIcon size={24} aria-hidden />
          </button>
        </div>
      </Box>
    </aside>
  )
}

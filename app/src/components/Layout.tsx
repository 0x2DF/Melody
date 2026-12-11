import * as RadixTooltip from '@radix-ui/react-tooltip'
import { Outlet } from 'react-router'
import { useCoreEvents } from '../useCoreEvents'
import { Box } from './Box'
import { Sidebar } from './Sidebar'
import { Toasts } from './Toasts'

export function Layout() {
  useCoreEvents()
  return (
    <RadixTooltip.Provider delayDuration={300}>
      <div className="flex h-full flex-col gap-2 p-2">
        <div className="flex min-h-0 flex-1 gap-2">
          <Sidebar />
          <main className="min-w-0 flex-1">
            <Box className="h-full overflow-y-auto">
              <Outlet />
            </Box>
          </main>
        </div>
        {/* Player bar slot: hidden while there is nothing to play. */}
        <div id="player-bar" hidden />
      </div>
      <Toasts />
    </RadixTooltip.Provider>
  )
}

import * as RadixTooltip from '@radix-ui/react-tooltip'
import { useEffect, useState } from 'react'
import { Outlet, useLocation } from 'react-router'
import { useUiStore } from '../stores/ui'
import { useCoreEvents } from '../useCoreEvents'
import { useFolders } from '../useLibrary'
import { Box } from './Box'
import { ScrollContext } from './ScrollContext'
import { Sidebar } from './Sidebar'
import { Toasts } from './Toasts'
import { Welcome } from './Welcome'

export function Layout() {
  useCoreEvents()
  const folders = useFolders().data
  const welcome = useUiStore((state) => state.welcome)
  const [scroll, setScroll] = useState<HTMLDivElement | null>(null)
  const { pathname } = useLocation()

  // Decided once, so adding the first folder does not close the screen.
  useEffect(() => {
    if (folders && welcome === 'undecided') {
      useUiStore.getState().setWelcome(folders.length === 0 ? 'open' : 'closed')
    }
  }, [folders, welcome])
  // A new page starts at the top.
  // In braces: current WebViews return a promise, which is not a cleanup.
  useEffect(() => {
    scroll?.scrollTo?.(0, 0)
  }, [scroll, pathname])

  return (
    <RadixTooltip.Provider delayDuration={300}>
      {welcome === 'open' ? (
        <Welcome />
      ) : (
        <div className="flex h-full flex-col gap-2 p-2">
          <div className="flex min-h-0 flex-1 gap-2">
            <Sidebar />
            <main className="min-w-0 flex-1">
              <Box ref={setScroll} className="h-full overflow-y-auto">
                <ScrollContext value={scroll}>
                  <Outlet />
                </ScrollContext>
              </Box>
            </main>
          </div>
          {/* Player bar slot: hidden while there is nothing to play. */}
          <div id="player-bar" hidden />
        </div>
      )}
      <Toasts />
    </RadixTooltip.Provider>
  )
}

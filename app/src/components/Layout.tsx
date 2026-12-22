import * as RadixTooltip from '@radix-ui/react-tooltip'
import { useEffect, useState } from 'react'
import { Outlet, useLocation } from 'react-router'
import { useShortcuts } from '../hooks/useShortcuts'
import { useSkin } from '../hooks/useSkin'
import { usePlayerStore } from '../stores/player'
import { useUiStore } from '../stores/ui'
import { useCoreEvents } from '../useCoreEvents'
import { useSettings } from '../useSettings'
import { useFolders } from '../useLibrary'
import { Box } from './Box'
import { cn } from './cn'
import { CreatePlaylistModal, DuplicateSongsModal } from './PlaylistDialogs'
import { NowPlaying } from './NowPlaying'
import { PlayerBar } from './PlayerBar'
import { SpectrogramDialog } from './SpectrogramDialog'
import { QueuePanel } from './QueuePanel'
import { ScrollContext } from './ScrollContext'
import { SignInModal } from './SignInModal'
import { Sidebar } from './Sidebar'
import { Toasts } from './Toasts'
import { TitleBar } from './TitleBar'
import { Welcome } from './Welcome'

export function Layout() {
  useCoreEvents()
  useShortcuts()
  useSkin()
  const player = usePlayerStore((state) => state.player)
  const current = player?.current
  const queueOpen = useUiStore((state) => state.queueOpen)
  const detailsOpen = useUiStore((state) => state.detailsOpen)
  const covered = detailsOpen && Boolean(current)
  const folders = useFolders().data
  const titleBar = useSettings().data?.['ui.titleBar'] ?? 'slim'
  const welcome = useUiStore((state) => state.welcome)
  const [scroll, setScroll] = useState<HTMLDivElement | null>(null)
  const { pathname, key } = useLocation()

  // Decided once, so adding the first folder does not close the screen.
  useEffect(() => {
    if (folders && welcome === 'undecided') {
      useUiStore.getState().setWelcome(folders.length === 0 ? 'open' : 'closed')
    }
  }, [folders, welcome])
  // Going anywhere leaves the Detailed Track View.
  useEffect(() => {
    useUiStore.getState().setDetailsOpen(false)
  }, [key])
  // A new page starts at the top.
  // In braces: current WebViews return a promise, which is not a cleanup.
  useEffect(() => {
    scroll?.scrollTo?.(0, 0)
  }, [scroll, pathname])

  return (
    <RadixTooltip.Provider delayDuration={300}>
      <div className="flex h-full flex-col">
        <TitleBar style={titleBar} />
        {welcome === 'open' ? (
          <Welcome />
        ) : (
          <div className="flex min-h-0 flex-1 flex-col gap-2 p-2">
            <div className="flex min-h-0 flex-1 gap-2">
              <Sidebar />
              <main className="relative min-w-0 flex-1">
                {/* While the details cover it: out of reach of the keyboard, and not drawn, as
                    their panel may be see-through. */}
                {/* Relative, so what a page positions absolutely (hidden inputs and text) scrolls
                    with it instead of stretching the window. */}
                <Box
                  ref={setScroll}
                  className={cn('relative h-full overflow-y-auto', covered && 'invisible')}
                  inert={covered}
                >
                  <ScrollContext value={scroll}>
                    <Outlet />
                  </ScrollContext>
                </Box>
                {detailsOpen && player && current && (
                  <NowPlaying player={player} current={current} />
                )}
              </main>
              {queueOpen && <QueuePanel />}
            </div>
            {/* Hidden while there is nothing to play. */}
            {player && current && <PlayerBar player={player} current={current} />}
          </div>
        )}
      </div>
      <CreatePlaylistModal />
      <DuplicateSongsModal />
      <SpectrogramDialog />
      <SignInModal />
      <Toasts />
    </RadixTooltip.Provider>
  )
}

import { QueryClientProvider } from '@tanstack/react-query'
import { act, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { createMemoryRouter, RouterProvider } from 'react-router'
import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  createMockTransport,
  mockFolder,
  mockItem,
  mockPlayer,
  mockPlaylist,
  mockTrack,
  type MockLibrary,
} from '../ipc/mock'
import { setTransport } from '../ipc/transport'
import { createQueryClient } from '../queryClient'
import { routes, VIEWS } from '../routes'

const windowApi = vi.hoisted(() => ({
  minimize: vi.fn(() => Promise.resolve()),
  close: vi.fn(() => Promise.resolve()),
  isFullscreen: vi.fn(() => Promise.resolve(false)),
  setFullscreen: vi.fn(() => Promise.resolve()),
}))
vi.mock('../ipc/window', () => ({
  windowMinimize: windowApi.minimize,
  windowClose: windowApi.close,
  windowIsFullscreen: windowApi.isFullscreen,
  windowSetFullscreen: windowApi.setFullscreen,
}))

const one = mockTrack('1', { title: 'So What' })
const album = {
  id: 'album',
  name: 'Kind of Blue',
  artist: 'Miles Davis',
  artistId: 'artist',
  trackCount: 1,
  durationMs: 65_000,
}

const base = (): Partial<MockLibrary> => ({
  folders: [mockFolder('Music')],
  tracks: [one],
  albums: [album],
  recentAlbums: [album],
  recentPlays: [one],
  artists: [{ id: 'artist', name: 'Miles Davis', albumCount: 1, trackCount: 1 }],
  playlists: [
    mockPlaylist('favorites', { kind: 'favorites', name: 'Favorites', entryCount: 2 }),
    mockPlaylist('most_played', { kind: 'most_played', name: '100 Most Played' }),
    mockPlaylist('mine', { name: 'Road trip', entryCount: 1 }),
  ],
  entries: { mine: [mockItem(one)] },
  report: [{ path: 'C:/Music/bad.mp3', reason: 'Could not be read', at: 1 }],
})

const playing = (): Partial<MockLibrary> => {
  const current = { entryId: 'e1', track: one }
  return {
    ...base(),
    player: mockPlayer({ status: 'paused', current, durationMs: 65_000 }),
    queue: { entries: [current], currentIndex: 0, shuffle: false, repeat: 'off', mode: 'queue' },
  }
}

function renderAt(path: string, library: Partial<MockLibrary> = base()) {
  const core = createMockTransport(library)
  setTransport(core.transport)
  const router = createMemoryRouter(routes, { initialEntries: [path] })
  render(
    <QueryClientProvider client={createQueryClient()}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  )
  return { core, router }
}

const calls = (core: ReturnType<typeof createMockTransport>, name: string) =>
  core.calls.filter(({ command }) => command === name)

afterEach(() => vi.restoreAllMocks())

describe('home', () => {
  it('shows the shortcuts, recent plays and recent albums', async () => {
    renderAt('/')

    const shortcuts = await screen.findByRole('list', { name: 'Shortcuts' })
    expect(within(shortcuts).getByRole('link', { name: /Favorites/ })).toHaveAttribute(
      'href',
      '/playlist/favorites',
    )
    expect(within(shortcuts).getByRole('link', { name: /100 Most Played/ })).toBeInTheDocument()
    expect(within(shortcuts).queryByRole('link', { name: /Road trip/ })).not.toBeInTheDocument()

    const played = await screen.findByRole('table', { name: 'Recently played' })
    expect(within(played).getByText('So What')).toBeInTheDocument()
    const added = await screen.findByRole('list', { name: 'Recently added albums' })
    expect(within(added).getByRole('link', { name: /Kind of Blue/ })).toBeInTheDocument()
  })

  it('says so while there is nothing recent', async () => {
    renderAt('/', { ...base(), recentAlbums: [], recentPlays: [] })

    expect(await screen.findByText('Songs you listen to show up here.')).toBeInTheDocument()
    expect(screen.getByText('Music found in your folders shows up here.')).toBeInTheDocument()
  })

  it('follows the history as plays are recorded', async () => {
    const { core } = renderAt('/', { ...base(), recentPlays: [] })
    await screen.findByText('Songs you listen to show up here.')

    core.library.recentPlays = [one]
    act(() => core.emit('history:changed', null))

    expect(await screen.findByRole('table', { name: 'Recently played' })).toBeInTheDocument()
  })
})

describe('settings', () => {
  it('changes how playback behaves', async () => {
    const { core } = renderAt('/settings')

    await userEvent.click(await screen.findByRole('tab', { name: 'Playback' }))
    await userEvent.click(await screen.findByRole('radio', { name: 'Add to the queue' }))
    await userEvent.click(screen.getByRole('switch', { name: 'Gapless playback' }))
    await userEvent.click(screen.getByRole('switch', { name: 'Volume normalisation' }))

    expect(calls(core, 'settings_set').map(({ args }) => args)).toEqual([
      { key: 'playback.queueBehaviour', value: 'add' },
      { key: 'playback.gapless', value: false },
      { key: 'playback.replayGain', value: true },
    ])
    await waitFor(() =>
      expect(screen.getByRole('switch', { name: 'Gapless playback' })).not.toBeChecked(),
    )
  })

  it('manages the scan folders and lists the shortcuts', async () => {
    const { core } = renderAt('/settings')

    await userEvent.click(await screen.findByRole('tab', { name: 'Library' }))
    const library = await screen.findByRole('region', { name: 'Library settings' })
    await userEvent.click(await within(library).findByRole('button', { name: 'Rescan' }))
    expect(calls(core, 'scan_start')).toHaveLength(1)
    expect(within(library).getByRole('link', { name: 'Scan report' })).toBeInTheDocument()
    expect(within(library).getByRole('button', { name: 'Remove Music' })).toBeInTheDocument()

    await userEvent.click(screen.getByRole('tab', { name: 'Playback' }))
    expect(screen.getByRole('cell', { name: 'Play or pause' })).toBeInTheDocument()
  })

  it('shows one category at a time, and moves between them by keyboard', async () => {
    const user = userEvent.setup()
    renderAt('/settings')

    const appearance = await screen.findByRole('tab', { name: 'Appearance' })
    expect(appearance).toHaveAttribute('aria-selected', 'true')
    expect(screen.getByRole('region', { name: 'Appearance settings' })).toBeInTheDocument()
    expect(screen.queryByRole('region', { name: 'Library settings' })).not.toBeInTheDocument()

    appearance.focus()
    await user.keyboard('{ArrowRight}')
    expect(screen.getByRole('tab', { name: 'Library' })).toHaveFocus()
    expect(screen.getByRole('tabpanel', { name: 'Library' })).toBeInTheDocument()
    expect(screen.getByRole('region', { name: 'Data settings' })).toBeInTheDocument()

    await user.keyboard('{End}')
    expect(screen.getByRole('tab', { name: 'Account' })).toHaveFocus()
    expect(screen.getByRole('region', { name: 'Reset settings' })).toBeInTheDocument()
    await user.keyboard('{ArrowRight}')
    expect(screen.getByRole('tab', { name: 'Appearance' })).toHaveFocus()
  })

  it('resets only once confirmed', async () => {
    const { core } = renderAt('/settings')

    await userEvent.click(await screen.findByRole('tab', { name: 'Account' }))
    await userEvent.click(screen.getByRole('button', { name: 'Reset settings' }))
    await userEvent.click(screen.getByRole('button', { name: 'Cancel' }))
    expect(calls(core, 'settings_reset')).toHaveLength(0)

    await userEvent.click(screen.getByRole('button', { name: 'Reset settings' }))
    await userEvent.click(screen.getByRole('button', { name: 'Reset' }))
    expect(calls(core, 'settings_reset')).toHaveLength(1)
    expect(await screen.findByText('Settings were reset.')).toBeInTheDocument()
  })
})

describe('offline indicator', () => {
  it('appears while the system reports no network', async () => {
    const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(true)
    renderAt('/')
    expect(screen.queryByText('Offline')).not.toBeInTheDocument()

    online.mockReturnValue(false)
    act(() => void window.dispatchEvent(new Event('offline')))
    expect(screen.getByText('Offline')).toBeInTheDocument()

    online.mockReturnValue(true)
    act(() => void window.dispatchEvent(new Event('online')))
    expect(screen.queryByText('Offline')).not.toBeInTheDocument()
  })
})

describe('a view that fails to load', () => {
  it('says why and can be tried again', async () => {
    const core = createMockTransport(base())
    let failing = true
    setTransport({
      ...core.transport,
      invoke: <T,>(command: string, args?: Record<string, unknown>) =>
        failing && command === 'library_artists'
          ? Promise.reject({ code: 'DB_ERROR', message: 'The database is busy.' })
          : core.transport.invoke<T>(command, args),
    })
    render(
      <QueryClientProvider client={createQueryClient()}>
        <RouterProvider
          router={createMemoryRouter(routes, { initialEntries: ['/library/artists'] })}
        />
      </QueryClientProvider>,
    )
    expect(await screen.findByRole('alert')).toHaveTextContent('The database is busy.')

    failing = false
    await userEvent.click(screen.getByRole('button', { name: 'Try again' }))
    expect(await screen.findByRole('link', { name: /Miles Davis/ })).toBeInTheDocument()
  })
})

describe('the detailed track view', () => {
  const open = async () => {
    const rendered = renderAt('/settings', playing())
    await userEvent.click(await screen.findByRole('button', { name: 'Show now playing' }))
    const view = screen.getByRole('region', { name: 'Now playing' })
    return { ...rendered, view }
  }

  it('runs an action once for a burst of clicks', async () => {
    const { core, view } = await open()

    await userEvent.dblClick(within(view).getByRole('button', { name: 'Play' }))
    await userEvent.dblClick(within(view).getByRole('button', { name: 'Favorite' }))
    await userEvent.dblClick(within(view).getByRole('button', { name: 'Shuffle' }))

    expect(calls(core, 'toggle')).toHaveLength(1)
    expect(calls(core, 'favorite_toggle')).toHaveLength(1)
    expect(calls(core, 'set_shuffle')).toHaveLength(1)
  })

  it('counts every press of next and previous', async () => {
    const { core, view } = await open()

    await userEvent.dblClick(within(view).getByRole('button', { name: 'Next' }))
    await userEvent.dblClick(within(view).getByRole('button', { name: 'Previous' }))

    expect(calls(core, 'next')).toHaveLength(2)
    expect(calls(core, 'previous')).toHaveLength(2)
  })

  it('does not draw the view it covers, which its see-through panel would show', async () => {
    const { view } = await open()
    const covered = screen.getByRole('heading', { level: 1, name: 'Settings', hidden: true })
    expect(covered.closest('.invisible')).not.toBeNull()

    await userEvent.click(within(view).getByRole('button', { name: 'Back' }))

    expect(covered.closest('.invisible')).toBeNull()
  })

  it('keeps the keyboard out of the view it covers, and returns to where it was', async () => {
    const { view } = await open()
    const covered = screen.getByRole('heading', { level: 1, name: 'Settings', hidden: true })
    expect(covered.closest('[inert]')).not.toBeNull()

    await userEvent.click(within(view).getByRole('button', { name: 'Back' }))

    expect(covered.closest('[inert]')).toBeNull()
    expect(screen.getByRole('button', { name: 'Show now playing' })).toHaveFocus()
  })
})

describe('accessible names', () => {
  const unnamed = () =>
    [...document.querySelectorAll<HTMLElement>('button, a[href], input, select, [role="slider"]')]
      .filter((control) => {
        const labelled =
          control.getAttribute('aria-label') ||
          control.textContent?.trim() ||
          (control as HTMLInputElement).labels?.[0]?.textContent?.trim()
        return !labelled
      })
      .map((control) => control.outerHTML)

  it.each(VIEWS)('name every control on $title', async ({ path }) => {
    renderAt(path.replace(':id', path.startsWith('/playlist') ? 'mine' : 'album'), playing())
    await screen.findByRole('region', { name: 'Player' })
    await waitFor(() => expect(screen.queryByText('Loading…')).not.toBeInTheDocument())

    expect(unnamed()).toEqual([])
  })

  it('name every control in the queue and the detailed view', async () => {
    renderAt('/', playing())
    await userEvent.click(await screen.findByRole('button', { name: 'Queue' }))
    await userEvent.click(screen.getByRole('button', { name: 'Show now playing' }))
    await screen.findByText('Lyrics not available')

    expect(unnamed()).toEqual([])
  })
})

describe('skins', () => {
  it('re-skins the app as soon as one is picked, and remembers it', async () => {
    const user = userEvent.setup()
    const { core } = renderAt('/settings')

    await user.click(await screen.findByRole('radio', { name: 'Phosphor' }))

    expect(calls(core, 'settings_set')).toEqual([
      { command: 'settings_set', args: { key: 'ui.skin', value: 'phosphor' } },
    ])
    await waitFor(() => expect(document.documentElement.dataset.skin).toBe('phosphor'))
    expect(screen.getByRole('radio', { name: 'Phosphor' })).toBeChecked()
    expect(localStorage.getItem('melody.skin')).toBe('phosphor')
  })
})

describe('window look', () => {
  it('applies a chosen title bar and transparency as soon as they are picked', async () => {
    const user = userEvent.setup()
    const { core } = renderAt('/settings')

    const bars = await screen.findByRole('group', { name: 'Title bar' })
    await user.click(within(bars).getByRole('radio', { name: 'Glass' }))
    const levels = screen.getByRole('group', { name: 'Transparency' })
    await user.click(within(levels).getByRole('button', { name: 'Clear' }))

    expect(calls(core, 'settings_set').map(({ args }) => args)).toEqual([
      { key: 'ui.titleBar', value: 'glass' },
      { key: 'ui.transparency', value: 'clear' },
    ])
    await waitFor(() => expect(document.documentElement.dataset.titleBar).toBe('glass'))
    expect(document.documentElement.dataset.transparency).toBe('clear')
  })

  it('steps through the four transparency levels on its slider', async () => {
    const user = userEvent.setup()
    renderAt('/settings')

    const slider = await screen.findByRole('slider', { name: 'Transparency' })
    expect(slider).toHaveAttribute('aria-valuetext', 'Off')
    slider.focus()
    for (const level of ['Blurred', 'Glass', 'Clear']) {
      await user.keyboard('{ArrowRight}')
      await waitFor(() => expect(slider).toHaveAttribute('aria-valuetext', level))
      expect(document.documentElement.dataset.transparency).toBe(level.toLowerCase())
    }
  })

  it('has minimize, full screen and exit buttons in its own title bar', async () => {
    const user = userEvent.setup()
    renderAt('/settings')

    const bar = await screen.findByRole('banner', { name: 'Window' })
    await user.click(within(bar).getByRole('button', { name: 'Minimize' }))
    await user.click(within(bar).getByRole('button', { name: 'Full screen' }))
    expect(windowApi.minimize).toHaveBeenCalled()
    expect(windowApi.setFullscreen).toHaveBeenCalledWith(true)
    expect(within(bar).getByRole('button', { name: 'Exit full screen' })).toBeInTheDocument()
    await user.click(within(bar).getByRole('button', { name: 'Exit' }))
    expect(windowApi.close).toHaveBeenCalled()
  })

  it('leaves the title bar to the system when asked', async () => {
    const user = userEvent.setup()
    renderAt('/settings')

    const bars = await screen.findByRole('group', { name: 'Title bar' })
    expect(screen.getByRole('banner', { name: 'Window' })).toBeInTheDocument()
    await user.click(within(bars).getByRole('radio', { name: 'System' }))
    await waitFor(() => expect(screen.queryByRole('banner', { name: 'Window' })).toBeNull())
  })
})

describe('data location', () => {
  it('shows where the data is', async () => {
    renderAt('/settings')

    await userEvent.click(await screen.findByRole('tab', { name: 'Library' }))
    const data = await screen.findByRole('region', { name: 'Data settings' })
    expect(await within(data).findByText('C:/Melody/data')).toBeInTheDocument()
    expect(within(data).queryByRole('alert')).not.toBeInTheDocument()
  })

  it('says why the data is not beside the app', async () => {
    renderAt('/settings', {
      ...base(),
      dataLocation: { path: 'C:/Users/me/AppData/Roaming', notice: 'notWritable' },
    })

    await userEvent.click(await screen.findByRole('tab', { name: 'Library' }))
    const data = await screen.findByRole('region', { name: 'Data settings' })
    expect(await within(data).findByRole('alert')).toHaveTextContent('cannot write')
  })

  it('announces a move that failed', async () => {
    renderAt('/', {
      ...base(),
      dataLocation: { path: 'C:/Users/me/AppData/Roaming', notice: 'moveFailed' },
    })

    expect(await screen.findByText(/could not be moved beside Melody/)).toBeInTheDocument()
  })
})

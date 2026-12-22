import { QueryClientProvider } from '@tanstack/react-query'
import { act, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { createMemoryRouter, RouterProvider } from 'react-router'
import { describe, expect, it } from 'vitest'
import {
  createMockTransport,
  mockFolder,
  mockPlayer,
  mockTrack,
  type MockLibrary,
} from '../ipc/mock'
import type { QueueItem } from '../ipc/player'
import { setTransport } from '../ipc/transport'
import { createQueryClient } from '../queryClient'
import { routes } from '../routes'
import { moveEntry, useQueueStore } from '../stores/queue'

const item = (id: string, availability: 'available' | 'unavailable' = 'available'): QueueItem => ({
  entryId: `e-${id}`,
  track: mockTrack(id, { availability }),
})

const entries = [item('1'), item('2'), item('3', 'unavailable')]

const playing: Partial<MockLibrary> = {
  folders: [mockFolder('Music')],
  player: mockPlayer({
    status: 'playing',
    current: entries[1],
    positionMs: 20_000,
    durationMs: 65_000,
    volume: 0.5,
  }),
  queue: { entries, currentIndex: 1, shuffle: false, repeat: 'off', mode: 'queue' },
}

function renderAt(path: string, library: Partial<MockLibrary> = playing) {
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

/** The commands that change something. */
const sent = (core: ReturnType<typeof createMockTransport>) =>
  core.calls
    .filter(
      ({ command }) =>
        !/(_get$|_list$|_state$|_status$|^library_|^history_|^scan_|^search$)/.test(command),
    )
    .map(({ command, args }) => (args ? [command, args] : [command]))

const bar = () => screen.findByRole('region', { name: 'Player' })

describe('track menus', () => {
  const openMenu = async (scope: HTMLElement, name: string) =>
    userEvent.click(await within(scope).findByRole('button', { name }))

  it('adds a queued song to a playlist, and shows its file', async () => {
    const { core } = renderAt('/', { ...playing, tracks: entries.map((entry) => entry.track) })
    await userEvent.click(within(await bar()).getByRole('button', { name: 'Queue' }))
    const queue = await screen.findByRole('complementary', { name: 'Queue' })

    await openMenu(queue, 'Options for Track 1')
    await userEvent.click(await screen.findByRole('menuitem', { name: 'Open in File Explorer' }))
    await openMenu(queue, 'Options for Track 1')
    await userEvent.click(await screen.findByRole('menuitem', { name: 'Add to playlist' }))
    await userEvent.keyboard('{ArrowRight}')
    expect(await screen.findByRole('menuitem', { name: 'New playlist…' })).toBeInTheDocument()

    expect(sent(core)).toContainEqual(['track_reveal', { id: '1' }])
  })

  it('offers no file where there is none on the device', async () => {
    renderAt('/')
    await userEvent.click(within(await bar()).getByRole('button', { name: 'Queue' }))
    const queue = await screen.findByRole('complementary', { name: 'Queue' })

    await openMenu(queue, 'Options for Track 3')

    expect(await screen.findByRole('menuitem', { name: 'Add to playlist' })).toBeInTheDocument()
    expect(
      screen.queryByRole('menuitem', { name: 'Open in File Explorer' }),
    ).not.toBeInTheDocument()
  })
})

describe('player bar', () => {
  it('is hidden while the queue is empty', async () => {
    const { core } = renderAt('/', { folders: [mockFolder('Music')] })
    await waitFor(() => expect(core.calls.map((c) => c.command)).toContain('player_get'))
    expect(screen.queryByRole('region', { name: 'Player' })).not.toBeInTheDocument()

    act(() => core.emit('player:state', mockPlayer({ status: 'paused', current: entries[0] })))
    expect(await bar()).toHaveTextContent('Track 1')
  })

  it('sends the controls to the core', async () => {
    const { core } = renderAt('/')
    const player = within(await bar())

    for (const name of ['Pause', 'Next', 'Shuffle', 'Repeat is off', 'Mute']) {
      await userEvent.click(player.getByRole('button', { name }))
    }

    expect(sent(core)).toEqual([
      ['toggle'],
      ['next'],
      ['set_shuffle', { shuffle: true }],
      ['set_repeat', { repeat: 'all' }],
      ['set_muted', { muted: true }],
    ])
  })

  it('follows the position and seeks from the keyboard', async () => {
    const { core } = renderAt('/')
    const player = within(await bar())
    expect(player.getByText('0:20')).toBeInTheDocument()

    act(() => core.emit('player:position', { positionMs: 30_400, durationMs: 65_000 }))
    expect(player.getByText('0:30')).toBeInTheDocument()

    player.getByRole('slider', { name: 'Seek' }).focus()
    await userEvent.keyboard('{End}')
    expect(sent(core)).toEqual([['seek', { ms: 65_000 }]])
  })

  it('offers the current track in its menu', async () => {
    const { core, router } = renderAt('/')
    const player = within(await bar())

    await userEvent.click(player.getByRole('button', { name: 'More options' }))
    expect(screen.getByRole('menuitem', { name: 'Add to playlist' })).toHaveAttribute(
      'aria-haspopup',
      'menu',
    )
    await userEvent.click(screen.getByRole('menuitem', { name: 'Remove from queue' }))
    await userEvent.click(player.getByRole('button', { name: 'More options' }))
    await userEvent.click(screen.getByRole('menuitem', { name: 'Go to album' }))

    expect(sent(core)).toEqual([['queue_remove', { entryId: 'e-2' }]])
    expect(router.state.location.pathname).toBe('/album/album')
  })

  it('shows the core’s notices', async () => {
    const { core } = renderAt('/')
    await bar()
    act(() => core.emit('player:error', { code: 'PLAY_UNAVAILABLE', message: 'Skipped “X”.' }))
    expect(await screen.findByText('Skipped “X”.')).toBeInTheDocument()
  })
})

describe('keyboard shortcuts', () => {
  it('control playback', async () => {
    const { core } = renderAt('/')
    await bar()

    await userEvent.keyboard(' ')
    await userEvent.keyboard('{Control>}{ArrowRight}{ArrowLeft}{ArrowUp}{ArrowDown}{/Control}')
    await userEvent.keyboard('{Shift>}{ArrowRight}{ArrowLeft}{/Shift}')

    expect(sent(core)).toEqual([
      ['toggle'],
      ['next'],
      ['previous'],
      ['set_volume', { volume: 0.55 }],
      ['set_volume', { volume: 0.45 }],
      ['seek', { ms: 30_000 }],
      ['seek', { ms: 10_000 }],
    ])
  })

  it('stay out of the way of typing and of focused buttons', async () => {
    const { core } = renderAt('/search')
    const player = within(await bar())

    await userEvent.type(screen.getByRole('searchbox'), 'a b')
    expect(sent(core)).toEqual([])

    // Reached with the keyboard, Space presses the button.
    player.getByRole('button', { name: 'Next' }).focus()
    await userEvent.keyboard(' ')
    expect(sent(core)).toEqual([['next']])

    // Clicked with the mouse, Space still plays and pauses.
    await userEvent.click(player.getByRole('button', { name: 'Next' }))
    await userEvent.keyboard(' ')
    expect(sent(core)).toEqual([['next'], ['next'], ['toggle']])
  })
})

describe('Detailed Track View', () => {
  it('opens from the bar and closes with Back or by going elsewhere', async () => {
    const { router } = renderAt('/search')
    const view = () => screen.queryByRole('region', { name: 'Now playing' })

    await userEvent.click(within(await bar()).getByRole('button', { name: 'Show now playing' }))
    expect(within(view()!).getByRole('heading', { name: 'Track 2' })).toBeInTheDocument()
    expect(view()).toHaveTextContent('Local file')

    await userEvent.click(within(view()!).getByRole('button', { name: 'Back' }))
    expect(view()).not.toBeInTheDocument()
    expect(router.state.location.pathname).toBe('/search')

    await userEvent.click(within(await bar()).getByRole('button', { name: 'Lyrics' }))
    await userEvent.click(within(view()!).getByRole('link', { name: 'Go to artist' }))
    expect(view()).not.toBeInTheDocument()
    expect(router.state.location.pathname).toBe('/artist/artist')
  })
})

describe('queue panel', () => {
  const open = async () => {
    await userEvent.click(within(await bar()).getByRole('button', { name: 'Queue' }))
    return within(screen.getByRole('complementary', { name: 'Queue' }))
  }

  it('lists history, the current entry and what is next', async () => {
    const { core } = renderAt('/')
    const queue = await open()

    expect(await queue.findByRole('heading', { name: 'History' })).toBeInTheDocument()
    expect(queue.getByRole('heading', { name: 'Now playing' })).toBeInTheDocument()
    expect(queue.getByRole('heading', { name: 'Up next' })).toBeInTheDocument()
    expect(queue.getByRole('button', { name: 'Play Track 3' })).toBeDisabled()
    expect(queue.getByRole('img', { name: 'Unavailable' })).toBeInTheDocument()

    await userEvent.click(queue.getByRole('button', { name: 'Play Track 1' }))
    await userEvent.click(queue.getByRole('button', { name: 'Remove Track 2' }))
    expect(sent(core)).toEqual([
      ['queue_play_entry', { entryId: 'e-1' }],
      ['queue_remove', { entryId: 'e-2' }],
    ])
  })

  it('refreshes when the core says the queue changed', async () => {
    const { core } = renderAt('/')
    const queue = await open()
    await queue.findByRole('button', { name: 'Play Track 1' })

    core.library.queue = { ...core.library.queue, entries: [], currentIndex: 0 }
    act(() => core.emit('queue:changed', null))

    expect(await queue.findByText(/The queue is empty/)).toBeInTheDocument()
  })

  it('restores the order when a move is refused', async () => {
    const { core } = renderAt('/', { ...playing, refuseMoves: true })
    await open()
    await waitFor(() => expect(useQueueStore.getState().queue).not.toBeNull())
    const order = () => useQueueStore.getState().queue!.entries.map((entry) => entry.entryId)

    act(() => moveEntry('e-2', 0))
    expect(order()).toEqual(['e-2', 'e-1', 'e-3'])
    expect(useQueueStore.getState().queue!.currentIndex).toBe(0)

    expect(await screen.findByText('Could not reorder.')).toBeInTheDocument()
    expect(order()).toEqual(['e-1', 'e-2', 'e-3'])
    expect(sent(core)).toEqual([['queue_move', { entryId: 'e-2', toIndex: 0 }]])
  })
})

describe('play actions', () => {
  const library: Partial<MockLibrary> = {
    folders: [mockFolder('Music')],
    tracks: [mockTrack('1'), mockTrack('2', { availability: 'unavailable' })],
  }
  const songs = { kind: 'library', query: { sort: 'title', descending: false, filter: '' } }

  it('play from the list a track was picked in', async () => {
    const { core } = renderAt('/library/songs', library)
    await userEvent.click(await screen.findByRole('button', { name: 'Play Track 1' }))
    await userEvent.dblClick(screen.getByText('Track 1'))
    await userEvent.click(screen.getByRole('button', { name: 'Shuffle' }))

    expect(sent(core)).toEqual([
      ['queue_play', { scope: songs, start: '1', shuffle: false }],
      ['queue_play', { scope: songs, start: '1', shuffle: false }],
      ['queue_play', { scope: songs, start: undefined, shuffle: true }],
    ])
  })

  it('queue a track, but not an unavailable one', async () => {
    const { core } = renderAt('/library/songs', library)
    await userEvent.click(await screen.findByRole('button', { name: 'Options for Track 1' }))
    await userEvent.click(screen.getByRole('menuitem', { name: 'Play next' }))
    expect(sent(core)).toEqual([['queue_play_next', { scope: { kind: 'tracks', ids: ['1'] } }]])

    expect(screen.getByRole('button', { name: 'Play Track 2' })).toBeDisabled()
    await userEvent.click(screen.getByRole('button', { name: 'Options for Track 2' }))
    expect(screen.getByRole('menuitem', { name: 'Add to queue' })).toHaveAttribute('data-disabled')
  })
})

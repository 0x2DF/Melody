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

const item = (id: string): QueueItem => ({ entryId: `e-${id}`, track: mockTrack(id) })
const entries = [item('1'), item('2'), item('3')]

const playing: Partial<MockLibrary> = {
  folders: [mockFolder('Music')],
  player: mockPlayer({ status: 'playing', current: entries[1], volume: 0.5 }),
  queue: { entries, currentIndex: 1, shuffle: false, repeat: 'off', mode: 'queue' },
}

function renderAt(path: string, library: Partial<MockLibrary> = playing) {
  const core = createMockTransport(library)
  setTransport(core.transport)
  render(
    <QueryClientProvider client={createQueryClient()}>
      <RouterProvider router={createMemoryRouter(routes, { initialEntries: [path] })} />
    </QueryClientProvider>,
  )
  return core
}

const commands = (core: ReturnType<typeof createMockTransport>) =>
  core.calls.map(({ command }) => command)

const mini = () => screen.findByRole('region', { name: 'Mini player' })

describe('mini player', () => {
  it('shows what is playing and what comes next, without the main layout', async () => {
    renderAt('/mini')
    const player = within(await mini())

    expect(await player.findByText('Track 2')).toBeInTheDocument()
    expect(player.getByText('Artist')).toBeInTheDocument()
    expect(await player.findByLabelText('Up next')).toHaveTextContent('Up next: Track 3 · Artist')
    expect(screen.queryByRole('navigation')).not.toBeInTheDocument()
    expect(screen.queryByRole('region', { name: 'Player' })).not.toBeInTheDocument()
  })

  it('says when nothing is queued after the current track', async () => {
    renderAt('/mini', {
      ...playing,
      queue: { ...playing.queue!, currentIndex: 2 },
      player: mockPlayer({ status: 'paused', current: entries[2] }),
    })
    expect(await screen.findByLabelText('Up next')).toHaveTextContent('Nothing queued after this')
  })

  it('sends the controls to the core', async () => {
    const core = renderAt('/mini')
    const player = within(await mini())
    await player.findByText('Track 2')

    for (const name of ['Pause', 'Next', 'Previous', 'Shuffle', 'Repeat is off', 'Mute']) {
      await userEvent.click(player.getByRole('button', { name }))
    }
    expect(commands(core)).toEqual(
      expect.arrayContaining([
        'toggle',
        'next',
        'previous',
        'set_shuffle',
        'set_repeat',
        'set_muted',
      ]),
    )
    expect(player.getByRole('slider', { name: 'Seek' })).toBeInTheDocument()
    expect(player.getByRole('slider', { name: 'Volume' })).toBeInTheDocument()
  })

  it('follows the core as the track changes', async () => {
    const core = renderAt('/mini')
    await screen.findByText('Track 2')

    act(() => core.emit('player:state', mockPlayer({ status: 'playing', current: entries[2] })))
    expect(await screen.findByText('Track 3')).toBeInTheDocument()
  })

  it('marks what is playing as a favorite, and shows it', async () => {
    const core = renderAt('/mini', { ...playing, tracks: entries.map((entry) => entry.track) })
    const heart = await screen.findByRole('button', { name: 'Favorite' })
    expect(heart).toHaveAttribute('aria-pressed', 'false')

    await userEvent.click(heart)

    await waitFor(() => expect(heart).toHaveAttribute('aria-pressed', 'true'))
    expect(commands(core)).toContain('favorite_toggle')
  })

  it('goes back to the main window', async () => {
    const core = renderAt('/mini')
    await userEvent.click(await screen.findByRole('button', { name: 'Back to Melody' }))
    expect(commands(core)).toContain('mini_player_close')
  })

  it('offers only the way back while nothing is playing', async () => {
    renderAt('/mini', { folders: [mockFolder('Music')] })
    const player = within(await mini())
    expect(await player.findByText('Nothing playing')).toBeInTheDocument()
    expect(player.getByRole('button', { name: 'Back to Melody' })).toBeInTheDocument()
    expect(player.queryByRole('button', { name: 'Next' })).not.toBeInTheDocument()
  })

  it('is opened from the player bar', async () => {
    const core = renderAt('/')
    const bar = await screen.findByRole('region', { name: 'Player' })
    await userEvent.click(within(bar).getByRole('button', { name: 'Mini player' }))
    await waitFor(() => expect(commands(core)).toContain('mini_player_open'))
  })
})

import { QueryClientProvider } from '@tanstack/react-query'
import { render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { createMemoryRouter, RouterProvider } from 'react-router'
import { describe, expect, it } from 'vitest'
import { currentLine } from '../components/lyrics'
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
import { routes } from '../routes'

const one = mockTrack('1')
const two = mockTrack('2')

const base: Partial<MockLibrary> = {
  folders: [mockFolder('Music')],
  tracks: [one, two],
}

function renderAt(path: string, library: Partial<MockLibrary> = base) {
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

const sent = (core: ReturnType<typeof createMockTransport>) =>
  core.calls
    .filter(
      ({ command }) =>
        !/(_get$|_list$|_state$|_status$|_matches$|^library_|^history_|^scan_|^search$)/.test(
          command,
        ),
    )
    .map(({ command, args }) => (args ? [command, args] : [command]))

const mine = mockPlaylist('mine', { name: 'Road trip', entryCount: 2 })

// A function, as the mock changes what it is given.
const playlistLibrary = (): Partial<MockLibrary> => ({
  ...base,
  playlists: [
    mockPlaylist('favorites', { kind: 'favorites', name: 'Favorites' }),
    mockPlaylist('most_played', { kind: 'most_played', name: '100 Most Played' }),
    mine,
  ],
  entries: { mine: [mockItem(one, 'a'), mockItem(two, 'b')] },
})

describe('playlists in the sidebar', () => {
  it('lists every playlist and creates one from the dialog', async () => {
    const { core, router } = renderAt('/', playlistLibrary())
    const list = await screen.findByRole('list', { name: 'Playlists' })
    expect(await within(list).findByRole('link', { name: 'Road trip' })).toHaveAttribute(
      'href',
      '/playlist/mine',
    )
    expect(within(list).getByRole('link', { name: 'Favorites' })).toBeInTheDocument()

    await userEvent.click(screen.getByRole('button', { name: 'Create playlist' }))
    await userEvent.type(screen.getByRole('textbox', { name: 'Name' }), 'Gym')
    await userEvent.click(screen.getByRole('button', { name: 'Create' }))

    await waitFor(() => expect(router.state.location.pathname).toMatch(/^\/playlist\/p/))
    expect(sent(core)).toEqual([['playlist_create', { name: 'Gym' }]])
    expect(await within(list).findByRole('link', { name: 'Gym' })).toBeInTheDocument()
  })
})

describe('adding to a playlist', () => {
  it('adds a track from its menu', async () => {
    const { core } = renderAt('/library/songs', { ...playlistLibrary(), entries: {} })
    await userEvent.click(await screen.findByRole('button', { name: 'Options for Track 1' }))
    await userEvent.click(screen.getByRole('menuitem', { name: 'Add to playlist' }))
    await userEvent.click(await screen.findByRole('menuitem', { name: 'Road trip' }))

    expect(sent(core)).toContainEqual([
      'playlist_add',
      { id: 'mine', scope: { kind: 'tracks', ids: ['1'] }, skipHeld: false },
    ])
    expect(await screen.findByText('Added 1 song to “Road trip”.')).toBeInTheDocument()
  })

  it('marks a playlist holding the song and asks before adding it again', async () => {
    const { core } = renderAt('/library/songs', playlistLibrary())
    await userEvent.click(await screen.findByRole('button', { name: 'Options for Track 1' }))
    await userEvent.click(screen.getByRole('menuitem', { name: 'Add to playlist' }))
    await userEvent.click(await screen.findByRole('menuitem', { name: /Road trip.*already added/ }))

    const dialog = await screen.findByRole('dialog', { name: 'Already added' })
    expect(dialog).toHaveAccessibleDescription('This song is already in “Road trip”.')
    expect(within(dialog).queryByRole('button', { name: /Skip/ })).not.toBeInTheDocument()
    expect(sent(core).map(([command]) => command)).not.toContain('playlist_add')

    await userEvent.click(within(dialog).getByRole('button', { name: 'Add anyway' }))

    expect(await screen.findByText('Added 1 song to “Road trip”.')).toBeInTheDocument()
    expect(sent(core)).toContainEqual([
      'playlist_add',
      { id: 'mine', scope: { kind: 'tracks', ids: ['1'] }, skipHeld: false },
    ])
  })

  it('creates a playlist for the track', async () => {
    const { core } = renderAt('/library/songs', playlistLibrary())
    await userEvent.click(await screen.findByRole('button', { name: 'Options for Track 2' }))
    await userEvent.click(screen.getByRole('menuitem', { name: 'Add to playlist' }))
    await userEvent.click(await screen.findByRole('menuitem', { name: 'New playlist…' }))
    await userEvent.type(screen.getByRole('textbox', { name: 'Name' }), 'Fresh')
    await userEvent.click(screen.getByRole('button', { name: 'Create' }))

    await waitFor(() =>
      expect(sent(core).map(([command]) => command)).toEqual(['playlist_create', 'playlist_add']),
    )
    expect(sent(core)[1][1]).toMatchObject({ scope: { kind: 'tracks', ids: ['2'] } })
  })
})

describe('favorites', () => {
  it('toggles from the heart', async () => {
    const { core } = renderAt('/library/songs')
    const hearts = await screen.findAllByRole('button', { name: 'Favorite' })
    expect(hearts[0]).toHaveAttribute('aria-pressed', 'false')

    await userEvent.click(hearts[0])
    expect(sent(core)).toEqual([['favorite_toggle', { trackId: '1' }]])
    await waitFor(() =>
      expect(screen.getAllByRole('button', { name: 'Favorite' })[0]).toHaveAttribute(
        'aria-pressed',
        'true',
      ),
    )
  })
})

describe('playlist view', () => {
  it('shows the entries and plays from one', async () => {
    const { core } = renderAt('/playlist/mine', playlistLibrary())
    expect(await screen.findByRole('heading', { name: 'Road trip' })).toBeInTheDocument()
    await userEvent.click(await screen.findByRole('button', { name: 'Play Track 2' }))
    expect(sent(core)).toEqual([
      ['queue_play', { scope: { kind: 'playlist', id: 'mine' }, start: 'b', shuffle: false }],
    ])
  })

  it('removes an entry from its menu', async () => {
    const { core } = renderAt('/playlist/mine', playlistLibrary())
    await userEvent.click(await screen.findByRole('button', { name: 'Options for Track 1' }))
    await userEvent.click(screen.getByRole('menuitem', { name: 'Remove from playlist' }))
    expect(sent(core)).toEqual([['playlist_remove', { id: 'mine', entryIds: ['a'] }]])
    await waitFor(() =>
      expect(screen.queryByRole('button', { name: 'Play Track 1' })).not.toBeInTheDocument(),
    )
  })

  it('asks before taking out the last entry', async () => {
    const library = { ...playlistLibrary(), entries: { mine: [mockItem(one, 'a')] } }
    const { core } = renderAt('/playlist/mine', library)
    await userEvent.click(await screen.findByRole('button', { name: 'Options for Track 1' }))
    await userEvent.click(screen.getByRole('menuitem', { name: 'Remove from playlist' }))
    expect(sent(core)).toEqual([])

    await userEvent.click(screen.getByRole('button', { name: 'Remove' }))
    expect(sent(core)).toEqual([['playlist_remove', { id: 'mine', entryIds: ['a'] }]])
  })

  it('keeps 100 Most Played read only', async () => {
    renderAt('/playlist/most_played', {
      ...playlistLibrary(),
      entries: { most_played: [mockItem(one, 'a')] },
    })
    await userEvent.click(await screen.findByRole('button', { name: 'Options for Track 1' }))
    expect(screen.queryByRole('menuitem', { name: 'Remove from playlist' })).toBeNull()
    expect(screen.queryByRole('button', { name: 'Move Track 1' })).toBeNull()
  })

  it('shows how many times each track was played in 100 Most Played only', async () => {
    renderAt('/playlist/most_played', {
      ...playlistLibrary(),
      entries: { most_played: [{ ...mockItem(one, 'a'), plays: 42 }] },
    })
    const table = await screen.findByRole('table', { name: 'Tracks' })
    expect(within(table).getByRole('columnheader', { name: 'Plays' })).toBeInTheDocument()
    expect(within(table).getByText('42')).toBeInTheDocument()
  })

  it('has no plays column in an ordinary playlist', async () => {
    renderAt('/playlist/mine', playlistLibrary())
    const table = await screen.findByRole('table', { name: 'Tracks' })
    expect(within(table).queryByRole('columnheader', { name: 'Plays' })).toBeNull()
  })

  it('deletes a playlist after confirming', async () => {
    const { core, router } = renderAt('/playlist/mine', playlistLibrary())
    await userEvent.click(await screen.findByRole('button', { name: 'More options' }))
    await userEvent.click(screen.getByRole('menuitem', { name: 'Delete playlist' }))
    await userEvent.click(screen.getByRole('button', { name: 'Delete' }))
    expect(sent(core)).toEqual([['playlist_delete', { id: 'mine' }]])
    await waitFor(() => expect(router.state.location.pathname).toBe('/library/playlists'))
  })

  it('exports in the chosen format', async () => {
    const { core } = renderAt('/playlist/mine', playlistLibrary())
    await userEvent.click(await screen.findByRole('button', { name: 'More options' }))
    await userEvent.click(screen.getByRole('menuitem', { name: 'Export as M3U8' }))
    expect(sent(core)).toEqual([['playlist_export', { id: 'mine', format: 'm3u8' }]])
  })

  it('says when a playlist is gone', async () => {
    renderAt('/playlist/none', playlistLibrary())
    expect(await screen.findByText('This playlist no longer exists.')).toBeInTheDocument()
  })
})

describe('playlists view', () => {
  it('imports a playlist and opens it', async () => {
    const { core, router } = renderAt('/library/playlists', {
      ...playlistLibrary(),
      imported: { playlist: mine, imported: 2, unavailable: 1 },
    })
    await userEvent.click(await screen.findByRole('button', { name: 'Import playlist' }))
    expect(sent(core)).toEqual([['playlist_import']])
    await waitFor(() => expect(router.state.location.pathname).toBe('/playlist/mine'))
  })
})

describe('saving the queue', () => {
  it('names the playlist', async () => {
    const queued = { entryId: 'e-1', track: one }
    const { core } = renderAt('/', {
      ...playlistLibrary(),
      player: mockPlayer({ status: 'playing', current: queued, durationMs: 65_000 }),
      queue: { entries: [queued], currentIndex: 0, shuffle: false, repeat: 'off', mode: 'queue' },
    })
    const player = within(await screen.findByRole('region', { name: 'Player' }))
    await userEvent.click(player.getByRole('button', { name: 'More options' }))
    await userEvent.click(screen.getByRole('menuitem', { name: 'Save queue as playlist' }))
    await userEvent.type(screen.getByRole('textbox', { name: 'Name' }), 'Tonight')
    await userEvent.click(screen.getByRole('button', { name: 'Save' }))
    expect(sent(core)).toEqual([['queue_save_as_playlist', { name: 'Tonight' }]])
  })
})

describe('lyrics', () => {
  const lines = [
    { timeMs: 1000, text: 'one' },
    { timeMs: 2000, text: 'two' },
    { timeMs: 3000, text: 'three' },
  ]

  it('finds the line being sung', () => {
    expect(currentLine(lines, 0)).toBe(-1)
    expect(currentLine(lines, 1000)).toBe(0)
    expect(currentLine(lines, 2999)).toBe(1)
    expect(currentLine(lines, 99_000)).toBe(2)
    expect(currentLine([], 5)).toBe(-1)
  })

  const playing = (lyrics: MockLibrary['lyrics']): Partial<MockLibrary> => {
    const current = { entryId: 'e-1', track: one }
    return {
      ...base,
      lyrics,
      player: mockPlayer({ status: 'playing', current, positionMs: 2500, durationMs: 65_000 }),
      queue: { entries: [current], currentIndex: 0, shuffle: false, repeat: 'off', mode: 'queue' },
    }
  }

  async function openDetails() {
    const player = within(await screen.findByRole('region', { name: 'Player' }))
    await userEvent.click(player.getByRole('button', { name: 'Lyrics' }))
    return within(await screen.findByRole('region', { name: 'Now playing' }))
  }

  it('highlights the current line and seeks on click', async () => {
    const { core } = renderAt('/', playing({ '1': { kind: 'synced', lines, source: 'sidecar' } }))
    const view = await openDetails()
    expect(await view.findByRole('button', { name: 'two' })).toHaveAttribute('aria-current', 'true')
    expect(view.getByRole('button', { name: 'one' })).not.toHaveAttribute('aria-current')

    await userEvent.click(view.getByRole('button', { name: 'three' }))
    expect(core.calls.at(-1)).toEqual({ command: 'seek', args: { ms: 3000 } })
  })

  it('shows plain lyrics', async () => {
    renderAt('/', playing({ '1': { kind: 'static', text: 'la la', source: 'embedded' } }))
    const view = await openDetails()
    expect(await view.findByText('la la')).toBeInTheDocument()
  })

  it('says when there are none', async () => {
    renderAt('/', playing({}))
    const view = await openDetails()
    expect(await view.findByText('Lyrics not available')).toBeInTheDocument()
  })
})

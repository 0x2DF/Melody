import { QueryClientProvider } from '@tanstack/react-query'
import { act, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { createMemoryRouter, RouterProvider } from 'react-router'
import { describe, expect, it } from 'vitest'
import { formatDuration } from '../format'
import { createMockTransport, mockFolder, mockTrack, type MockLibrary } from '../ipc/mock'
import { setTransport } from '../ipc/transport'
import { createQueryClient } from '../queryClient'
import { routes } from '../routes'

function renderAt(path: string, library: Partial<MockLibrary> = {}) {
  const core = createMockTransport(library)
  setTransport(core.transport)
  const router = createMemoryRouter(routes, { initialEntries: [path] })
  render(
    <QueryClientProvider client={createQueryClient()}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  )
  return core
}

const commands = (core: ReturnType<typeof createMockTransport>) =>
  core.calls.map((call) => call.command)

const music = { folders: [mockFolder('Music')] }

describe('first run', () => {
  it('collects folders one at a time, then continues into the app', async () => {
    const core = renderAt('/', { picked: mockFolder('Music', { trackCount: 3 }) })

    await userEvent.click(await screen.findByRole('button', { name: 'Choose music folders' }))

    expect(await screen.findByText('3 tracks')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Add another folder' })).toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: 'Continue' }))
    expect(screen.getByRole('heading', { level: 1, name: 'Home' })).toBeInTheDocument()
    expect(commands(core)).toContain('folders_add')
  })

  it('can be skipped, leaving an Add folder prompt in library views', async () => {
    renderAt('/library/albums')

    await userEvent.click(await screen.findByRole('button', { name: 'Skip for now' }))

    expect(screen.getByRole('button', { name: 'Add folder' })).toBeInTheDocument()
  })

  it('is not shown once there is a folder', async () => {
    const core = renderAt('/', music)
    await waitFor(() => expect(commands(core)).toContain('folders_list'))
    expect(screen.queryByText('Welcome to Melody')).not.toBeInTheDocument()
  })
})

describe('library views', () => {
  it('lists songs and marks the unavailable ones', async () => {
    renderAt('/library/songs', {
      ...music,
      tracks: [mockTrack('1'), mockTrack('2', { availability: 'unavailable' })],
    })

    const table = await screen.findByRole('table', { name: 'Songs' })
    expect(await within(table).findByText('Track 2')).toBeInTheDocument()
    expect(within(table).getAllByRole('img', { name: 'Unavailable' })).toHaveLength(1)
    expect(within(table).getAllByText('1:05')).toHaveLength(2)
    expect(screen.getByText('2 songs')).toBeInTheDocument()
  })

  it('shows each track’s quality, unless that is switched off', async () => {
    const core = renderAt('/library/songs', {
      ...music,
      tracks: [mockTrack('1'), mockTrack('2', { codec: 'FLAC', bitrateKbps: 900 })],
    })

    const table = await screen.findByRole('table', { name: 'Songs' })
    expect(await within(table).findByText('MP3 320')).toBeInTheDocument()
    expect(within(table).getByText('FLAC')).toBeInTheDocument()

    await act(() => core.transport.invoke('settings_set', { key: 'ui.showQuality', value: false }))

    await waitFor(() =>
      expect(
        within(table).queryByRole('columnheader', { name: 'Quality' }),
      ).not.toBeInTheDocument(),
    )
    expect(within(table).queryByText('MP3 320')).not.toBeInTheDocument()
  })

  it('sorts and filters songs in the core', async () => {
    const core = renderAt('/library/songs', { ...music, tracks: [mockTrack('1')] })
    const query = () => core.calls.findLast((call) => call.command === 'library_tracks')?.args

    await userEvent.click(await screen.findByRole('button', { name: 'Artist' }))
    await waitFor(() => expect(query()).toMatchObject({ query: { sort: 'artist' } }))
    await userEvent.type(screen.getByRole('textbox', { name: 'Filter songs' }), 'zz')

    await waitFor(() => expect(query()).toMatchObject({ query: { filter: 'zz' } }))
    expect(await screen.findByText('0 songs')).toBeInTheDocument()
  })

  it('refreshes when the core says the library changed', async () => {
    const core = renderAt('/library/songs', { ...music, tracks: [mockTrack('1')] })
    expect(await screen.findByText('1 song')).toBeInTheDocument()

    core.library.tracks = [mockTrack('1'), mockTrack('2')]
    act(() => core.emit('library:changed', null))

    expect(await screen.findByText('2 songs')).toBeInTheDocument()
  })

  it('shows albums with artwork from the image scheme', async () => {
    renderAt('/library/albums', {
      ...music,
      albums: [
        {
          id: 'a1',
          name: 'Kind of Blue',
          artist: 'Miles Davis',
          artistId: 'm',
          year: 1959,
          trackCount: 5,
          durationMs: 1000,
          artworkId: 'abc',
        },
      ],
    })

    const card = await screen.findByRole('link', { name: /Kind of Blue/ })
    expect(card).toHaveAttribute('href', '/album/a1')
    expect(card.querySelector('img')).toHaveAttribute('src', 'melodyimg://abc-300')
  })

  it('browses the folder tree', async () => {
    renderAt('/library/folders', {
      ...music,
      listings: {
        'Music/': {
          folderId: 'Music',
          path: '',
          folders: [{ name: 'Jazz', path: 'Jazz', trackCount: 1 }],
          tracks: [],
        },
        'Music/Jazz': {
          folderId: 'Music',
          path: 'Jazz',
          folders: [],
          tracks: [mockTrack('deep')],
        },
      },
    })

    await userEvent.click(await screen.findByRole('button', { name: 'Expand Music' }))
    await userEvent.click(await screen.findByRole('button', { name: /^Jazz/ }))

    expect(await screen.findByText('Track deep')).toBeInTheDocument()
  })

  it('shows how many files are in each folder, subfolders included', async () => {
    renderAt('/library/folders', {
      folders: [mockFolder('Music', { trackCount: 12 })],
      listings: {
        'Music/': {
          folderId: 'Music',
          path: '',
          folders: [
            { name: 'Jazz', path: 'Jazz', trackCount: 7 },
            { name: 'Single', path: 'Single', trackCount: 1 },
          ],
          tracks: [],
        },
      },
    })

    expect(await screen.findByRole('button', { name: 'Music 12 files' })).toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: 'Expand Music' }))
    expect(await screen.findByRole('button', { name: 'Jazz 7 files' })).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Single 1 file' })).toBeInTheDocument()
  })

  it('sorts and filters the tracks of a folder', async () => {
    renderAt('/library/folders', {
      ...music,
      listings: {
        'Music/': {
          folderId: 'Music',
          path: '',
          folders: [],
          tracks: [mockTrack('b', { trackNo: 1 }), mockTrack('a', { trackNo: 2, artist: 'Zed' })],
        },
      },
    })
    await userEvent.click(await screen.findByRole('button', { name: /^Music/ }))
    const table = await screen.findByRole('table', { name: 'Folder tracks' })
    const titles = () =>
      within(table)
        .getAllByTitle(/^Track/)
        .map((cell) => cell.textContent)
    expect(titles()).toEqual(['Track b', 'Track a'])

    await userEvent.click(within(table).getByRole('button', { name: 'Title' }))
    expect(titles()).toEqual(['Track a', 'Track b'])

    await userEvent.type(screen.getByRole('textbox', { name: 'Filter folder tracks' }), 'zed')
    expect(titles()).toEqual(['Track a'])
  })

  it('sorts artists', async () => {
    const artist = (id: string, name: string, trackCount: number) => ({
      id,
      name,
      albumCount: 1,
      trackCount,
    })
    renderAt('/library/artists', {
      ...music,
      artists: [artist('1', 'Abba', 1), artist('2', 'Zappa', 9)],
    })

    await userEvent.selectOptions(await screen.findByRole('combobox'), 'songs')

    const names = within(screen.getByRole('list', { name: 'Artists' }))
      .getAllByRole('link')
      .map((link) => link.getAttribute('href'))
    expect(names).toEqual(['/artist/2', '/artist/1'])
  })

  it('removes a folder only after confirmation', async () => {
    const core = renderAt('/library/folders', music)

    await userEvent.click(await screen.findByRole('button', { name: 'Remove Music' }))
    expect(commands(core)).not.toContain('folders_remove')
    await userEvent.click(screen.getByRole('button', { name: 'Remove folder' }))

    await waitFor(() =>
      expect(core.calls).toContainEqual({ command: 'folders_remove', args: { id: 'Music' } }),
    )
  })

  it('warns about unreachable and empty folders', async () => {
    renderAt('/library/songs', {
      folders: [mockFolder('USB', { reachable: false }), mockFolder('Docs', { trackCount: 0 })],
    })

    expect(await screen.findByText(/cannot be reached: USB/)).toBeInTheDocument()
    expect(screen.getByText(/No supported audio files were found in Docs/)).toBeInTheDocument()
  })

  it('lists skipped files in the scan report', async () => {
    renderAt('/library/folders/report', {
      ...music,
      report: [{ path: 'C:/Music/x.mp3', reason: 'The file is damaged.', at: 1 }],
    })

    expect(await screen.findByText('C:/Music/x.mp3')).toBeInTheDocument()
  })
})

describe('search', () => {
  it('searches the library after typing stops', async () => {
    const core = renderAt('/search', { ...music, tracks: [mockTrack('1')] })

    await userEvent.type(await screen.findByRole('searchbox'), 'track')

    expect(await screen.findByRole('table', { name: 'Library results' })).toBeInTheDocument()
    expect(core.calls.filter((call) => call.command === 'search')).toEqual([
      { command: 'search', args: { query: 'track', scopes: ['library'] } },
    ])
  })

  it('suggests broadening the query when nothing matches', async () => {
    renderAt('/search?q=zzz', music)
    expect(await screen.findByText(/Try fewer or shorter words/)).toBeInTheDocument()
  })
})

describe('scan progress', () => {
  it('shows while files are read and goes when the scan ends', async () => {
    const core = renderAt('/', music)
    await waitFor(() => expect(commands(core)).toContain('folders_list'))

    act(() => core.emit('scan:progress', { processed: 500, total: 2000 }))
    expect(screen.getByRole('progressbar')).toHaveAttribute('value', '500')

    act(() => core.emit('scan:finished', {}))
    expect(screen.queryByRole('progressbar')).not.toBeInTheDocument()
  })
})

describe('formatDuration', () => {
  it('adds hours only when needed', () => {
    expect(formatDuration(65_000)).toBe('1:05')
    expect(formatDuration(3_600_000)).toBe('1:00:00')
  })
})

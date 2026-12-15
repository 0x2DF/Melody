import { QueryClientProvider } from '@tanstack/react-query'
import { act, render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { createMemoryRouter, RouterProvider } from 'react-router'
import { describe, expect, it } from 'vitest'
import {
  createMockTransport,
  mockAuth,
  mockFolder,
  mockSource,
  mockTrack,
  mockUser,
  type MockLibrary,
} from '../ipc/mock'
import { setTransport } from '../ipc/transport'
import { createQueryClient } from '../queryClient'
import { routes } from '../routes'

const signedIn = () => mockAuth(mockUser())
const jamendo = mockSource('j', { kind: 'jamendo', name: 'Jamendo', isPreset: true })
const preset = mockTrack('p', {
  title: 'Blue Tide',
  origin: 'preset',
  sourceId: 'j',
  itemId: '7',
})
const local = mockTrack('l', { title: 'Blue Home' })

function renderAt(path: string, library: Partial<MockLibrary>) {
  const core = createMockTransport({ folders: [mockFolder('Music')], ...library })
  setTransport(core.transport)
  render(
    <QueryClientProvider client={createQueryClient()}>
      <RouterProvider router={createMemoryRouter(routes, { initialEntries: [path] })} />
    </QueryClientProvider>,
  )
  return core
}

const sent = (core: ReturnType<typeof createMockTransport>, name: string) =>
  core.calls.filter(({ command }) => command === name).map(({ args }) => args)

describe('search across sources', () => {
  const answer = (failed: boolean) => ({
    query: 'blue',
    source: { sourceId: 'j', name: 'Jamendo', origin: 'preset' },
    tracks: failed ? [] : [preset],
    failed,
  })

  it('shows library results at once and preset results as they arrive', async () => {
    const core = renderAt('/search?q=blue', {
      auth: signedIn(),
      tracks: [local],
      presets: [jamendo],
    })
    const library = await screen.findByRole('region', { name: 'Library results' })
    expect(await within(library).findByText('Blue Home')).toBeInTheDocument()
    expect(screen.getByText('Searching Jamendo…')).toBeInTheDocument()

    act(() => core.emit('search:remote_results', answer(false)))
    const remote = screen.getByRole('region', { name: 'Preset sources results' })
    expect(within(remote).getByText('Blue Tide')).toBeInTheDocument()
    expect(screen.queryByText('Searching Jamendo…')).not.toBeInTheDocument()
  })

  it('says which source could not be searched, and that nothing was found', async () => {
    const core = renderAt('/search?q=blue', { auth: signedIn(), presets: [jamendo] })
    expect(await screen.findByText('Searching Jamendo…')).toBeInTheDocument()
    act(() => core.emit('search:remote_results', answer(true)))
    expect(screen.getByText('Couldn’t search Jamendo.')).toBeInTheDocument()
    expect(screen.getByText(/No results for “blue”/)).toHaveTextContent('preset sources')
  })

  it('searches the library only when signed out', async () => {
    const core = renderAt('/search?q=blue', { tracks: [local], presets: [jamendo] })
    expect(await screen.findByText('Blue Home')).toBeInTheDocument()
    expect(sent(core, 'search')).toEqual([{ query: 'blue', scopes: ['library'] }])
  })
})

describe('explore', () => {
  it('asks a signed-out user to sign in', async () => {
    renderAt('/explore', {})
    expect(await screen.findByRole('heading', { name: 'Sign in to use this' })).toBeInTheDocument()
  })

  it('shows each section and narrows them to a source', async () => {
    const nas = mockSource('n', { name: 'Home NAS' })
    const core = renderAt('/explore', {
      auth: signedIn(),
      sources: [nas],
      presets: [jamendo],
      tracks: [mockTrack('c', { title: 'Fresh', origin: 'catalog' }), preset],
      unreachable: [],
    })
    const popular = await screen.findByRole('region', { name: 'Popular on Jamendo' })
    expect(await within(popular).findByText('Blue Tide')).toBeInTheDocument()
    const added = screen.getByRole('region', { name: 'New in your sources' })
    expect(await within(added).findByText('Fresh')).toBeInTheDocument()

    await userEvent.click(await screen.findByRole('button', { name: 'jazz' }))
    expect(await screen.findByRole('table', { name: 'jazz tracks' })).toBeInTheDocument()

    const filter = screen.getByRole('group', { name: 'Filter by source' })
    await userEvent.click(within(filter).getByRole('button', { name: 'Home NAS' }))
    expect(screen.queryByRole('region', { name: 'Popular on Jamendo' })).not.toBeInTheDocument()
    expect(sent(core, 'explore_new').at(-1)).toEqual({ sourceId: 'n' })
  })

  it('notes a preset that can’t be reached', async () => {
    renderAt('/explore', { auth: signedIn(), presets: [jamendo], unreachable: ['Jamendo'] })
    const popular = await screen.findByRole('region', { name: 'Popular on Jamendo' })
    expect(
      await within(popular).findByText('Jamendo can’t be reached right now.'),
    ).toBeInTheDocument()
  })

  it('hides a preset from Settings', async () => {
    const core = renderAt('/settings', { auth: signedIn(), presets: [jamendo] })
    await userEvent.click(await screen.findByRole('tab', { name: 'Sources' }))
    const toggle = await screen.findByRole('switch', { name: 'Show Jamendo' })
    expect(toggle).toBeChecked()
    await userEvent.click(toggle)
    expect(sent(core, 'preset_toggle')).toEqual([{ id: 'j', enabled: false }])
  })
})

describe('home', () => {
  it('lists albums from catalog sources for a signed-in user', async () => {
    renderAt('/', {
      auth: signedIn(),
      sourceAlbums: [
        {
          id: 'a',
          name: 'Remote Album',
          artist: 'Ana',
          artistId: 'ana',
          trackCount: 3,
          durationMs: 1,
        },
      ],
    })
    const section = await screen.findByRole('region', { name: 'From your sources' })
    expect(within(section).getByText('Remote Album')).toBeInTheDocument()
  })
})

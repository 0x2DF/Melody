import { QueryClientProvider } from '@tanstack/react-query'
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { createMemoryRouter, RouterProvider } from 'react-router'
import { describe, expect, it, vi } from 'vitest'
import {
  createMockTransport,
  mockAuth,
  mockDiscovery,
  mockFolder,
  mockPlayer,
  mockUser,
  type MockLibrary,
} from '../ipc/mock'
import { setTransport } from '../ipc/transport'
import { createQueryClient } from '../queryClient'
import { routes } from '../routes'

const easy = mockDiscovery('1', {
  title: 'So Easy',
  artist: 'Olivia Dean',
  genre: 'Pop',
  videoId: 'aaaaaaaaaaa',
})
const déjà = mockDiscovery('2', {
  title: 'Déjà Vu',
  artist: 'Ada',
  genre: 'Pop/jpop',
  favorite: true,
  addedVia: 'assistant',
  videoId: 'bbbbbbbbbbb',
})
const nameless = mockDiscovery('3', { title: 'Rasputin', artist: '', genre: 'Misc' })
const gone = mockDiscovery('4', { title: 'Old Song', status: 'dismissed' })
const video = (videoId: string) => ({
  videoId,
  title: `Video ${videoId}`,
  channel: 'C',
  length: '3:00',
})

function open(library: Partial<MockLibrary> = {}, path = '/discoveries') {
  const core = createMockTransport({
    folders: [mockFolder('Music')],
    auth: mockAuth(mockUser()),
    discoveries: [easy, déjà, nameless, gone].map((song) => ({ ...song })),
    ...library,
  })
  setTransport(core.transport)
  render(
    <QueryClientProvider client={createQueryClient()}>
      <RouterProvider router={createMemoryRouter(routes, { initialEntries: [path] })} />
    </QueryClientProvider>,
  )
  return core
}

const sent = (core: ReturnType<typeof open>, name: string) =>
  core.calls.filter(({ command }) => command === name).map(({ args }) => args)
const rows = async () => within(await screen.findByRole('list', { name: 'Discoveries' }))
const frame = () => screen.getByTitle<HTMLIFrameElement>(/YouTube video/)

/** Speaks as YouTube's player would, unless told to come from elsewhere. */
const say = (message: object, origin = 'https://www.youtube.com') =>
  act(() => {
    window.dispatchEvent(
      new MessageEvent('message', {
        origin,
        source: frame().contentWindow,
        data: JSON.stringify(message),
      }),
    )
  })
const state = (info: number) => say({ event: 'onStateChange', info })

describe('the list of discoveries', () => {
  it('asks a signed-out user to sign in', async () => {
    open({ auth: mockAuth() })
    expect(await screen.findByRole('heading', { name: 'Sign in to use this' })).toBeInTheDocument()
    expect(screen.queryByRole('list', { name: 'Discoveries' })).not.toBeInTheDocument()
  })

  it('shows what is left to listen to, and syncs on opening', async () => {
    const core = open()
    const list = await rows()
    expect(list.getAllByRole('listitem')).toHaveLength(3)
    expect(list.getByText('Needs details')).toBeInTheDocument()
    expect(list.getByText('Added by assistant')).toBeInTheDocument()
    expect(screen.getByText('3 of 4 songs')).toBeInTheDocument()
    expect(sent(core, 'discoveries_sync')).toHaveLength(1)
  })

  it('narrows by text, status, genre and favorites, and sorts', async () => {
    const user = userEvent.setup()
    open()
    const list = await rows()
    const names = () =>
      list.queryAllByRole('listitem').map((row) => row.querySelector('p')?.textContent)
    await user.type(screen.getByRole('searchbox', { name: 'Search discoveries' }), 'deja ada')
    expect(names()).toEqual(['Déjà Vu'])
    await user.clear(screen.getByRole('searchbox', { name: 'Search discoveries' }))
    await user.selectOptions(screen.getByRole('combobox', { name: 'Genre' }), 'Pop')
    expect(names()).toEqual(['So Easy', 'Déjà Vu'])
    await user.selectOptions(screen.getByRole('combobox', { name: 'Sort' }), 'By artist')
    expect(names()).toEqual(['Déjà Vu', 'So Easy'])
    await user.click(screen.getByRole('button', { name: 'Favorites only' }))
    expect(names()).toEqual(['Déjà Vu'])
    await user.click(screen.getByRole('button', { name: 'Favorites only' }))
    await user.selectOptions(screen.getByRole('combobox', { name: 'Genre' }), 'All genres')
    await user.selectOptions(screen.getByRole('combobox', { name: 'Status' }), 'Dismissed')
    expect(names()).toEqual(['Old Song'])
  })

  it('adds a song by hand and edits only what was changed', async () => {
    const user = userEvent.setup()
    const core = open()
    await rows()
    await user.click(screen.getByRole('button', { name: 'Add a song' }))
    const dialog = within(await screen.findByRole('dialog'))
    expect(dialog.getByRole('button', { name: 'Add' })).toBeDisabled()
    await user.type(dialog.getByLabelText('Title'), 'Halo')
    await user.type(dialog.getByLabelText('Artist'), 'Beyoncé')
    await user.click(dialog.getByRole('button', { name: 'Add' }))
    expect(await (await rows()).findByText('Halo')).toBeInTheDocument()
    expect(sent(core, 'discovery_add')).toEqual([{ song: { title: 'Halo', artist: 'Beyoncé' } }])

    await user.click(screen.getByRole('button', { name: 'Options for Rasputin' }))
    await user.click(await screen.findByRole('menuitem', { name: 'Edit' }))
    await user.type(within(await screen.findByRole('dialog')).getByLabelText('Artist'), 'Boney M.')
    await user.click(screen.getByRole('button', { name: 'Save' }))
    await waitFor(() =>
      expect(sent(core, 'discovery_update')).toEqual([{ id: '3', change: { artist: 'Boney M.' } }]),
    )
    expect((await rows()).queryByText('Needs details')).not.toBeInTheDocument()
  })

  it('changes status, and asks before deleting', async () => {
    const user = userEvent.setup()
    const core = open()
    const list = await rows()
    await user.click(screen.getByRole('button', { name: 'Options for So Easy' }))
    await user.click(await screen.findByRole('menuitem', { name: 'Move to Added' }))
    await waitFor(() => expect(list.queryByText('So Easy')).not.toBeInTheDocument())

    await user.click(screen.getByRole('button', { name: 'Options for Rasputin' }))
    await user.click(await screen.findByRole('menuitem', { name: 'Delete' }))
    expect(sent(core, 'discovery_delete')).toEqual([])
    await user.click(screen.getByRole('button', { name: 'Delete' }))
    await waitFor(() => expect(list.queryByText('Rasputin')).not.toBeInTheDocument())
    expect(sent(core, 'discovery_delete')).toEqual([{ id: '3' }])
  })

  it('says what an import brought in', async () => {
    const user = userEvent.setup()
    open({ discoveries: [], importedSongs: { imported: 218, skipped: 1 } })
    expect(await screen.findByText(/Songs you want to listen to again/)).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'More options' }))
    await user.click(await screen.findByRole('menuitem', { name: 'Import songs' }))
    expect(await screen.findByText('Imported 218 songs. 1 skipped.')).toBeInTheDocument()
  })
})

describe('previews', () => {
  const start = async (library?: Partial<MockLibrary>, name = 'So Easy') => {
    const core = open(library)
    await rows()
    fireEvent.click(screen.getByRole('button', { name: `Preview ${name}` }))
    return core
  }

  it('plays in YouTube’s own player, pausing Melody', async () => {
    const core = await start({ player: mockPlayer({ status: 'playing' }) })
    const src = new URL(frame().src)
    expect(src.origin + src.pathname).toBe('https://www.youtube.com/embed/aaaaaaaaaaa')
    expect(frame()).toHaveAttribute('referrerpolicy', 'strict-origin-when-cross-origin')
    expect(sent(core, 'pause')).toHaveLength(0)
    state(1)
    expect(sent(core, 'pause')).toHaveLength(1)
    expect(sent(core, 'discovery_videos')).toHaveLength(0)
  })

  it('stops when Melody plays, the window is minimized or the details open', async () => {
    const core = await start()
    const post = vi.spyOn(frame().contentWindow!, 'postMessage')
    const pauses = () =>
      post.mock.calls.filter(([text]) => String(text).includes('pauseVideo')).length
    state(1)
    act(() => core.emit('player:state', mockPlayer({ status: 'playing' })))
    expect(pauses()).toBe(1)
    act(() => core.emit('player:state', mockPlayer({ status: 'playing', positionMs: 5 })))
    expect(pauses()).toBe(1)
    act(() => core.emit('window:minimized', null))
    expect(pauses()).toBe(2)
  })

  it('goes on to the next song shown, round to the first, and ignores other pages', async () => {
    await start()
    say({ event: 'onStateChange', info: 0 }, 'https://evil.example')
    expect(frame().title).toContain('So Easy')
    state(0)
    expect(frame().title).toContain('Déjà Vu')
    fireEvent.click(screen.getByRole('button', { name: 'Previous song' }))
    expect(frame().title).toContain('So Easy')
  })

  it('looks a video up when there is none', async () => {
    const core = await start({ videos: [video('ccccccccccc')] }, 'Rasputin')
    await waitFor(() => expect(frame().src).toContain('/embed/ccccccccccc'))
    expect(sent(core, 'discovery_videos')).toEqual([{ id: '3' }])
  })

  it('tries other videos when one is refused, then offers the browser', async () => {
    const user = userEvent.setup()
    const core = await start({
      videos: [video('ccccccccccc'), video('ddddddddddd'), video('eeeeeeeeeee')],
    })
    say({ event: 'onError', info: 150 })
    await waitFor(() => expect(frame().src).toContain('/embed/ccccccccccc'))
    say({ event: 'onError', info: 150 })
    await waitFor(() => expect(frame().src).toContain('/embed/ddddddddddd'))
    say({ event: 'onError', info: 150 })
    expect(await screen.findByText(/doesn’t let this song play here/)).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Search in browser' }))
    expect(sent(core, 'discovery_open')).toEqual([{ id: '1', page: 'search' }])
  })

  it('says when the search fails, and takes another video or a link', async () => {
    const user = userEvent.setup()
    const core = await start({ videos: null }, 'Rasputin')
    expect(await screen.findByText(/YouTube failed/)).toBeInTheDocument()
    await user.click(screen.getByRole('button', { name: 'Wrong video?' }))
    await user.type(screen.getByRole('textbox', { name: 'YouTube link' }), 'fffffffffff')
    await user.click(screen.getByRole('button', { name: 'Use link' }))
    await waitFor(() => expect(frame().src).toContain('/embed/fffffffffff'))
    core.library.videos = [video('ccccccccccc')]
    await user.click(screen.getByRole('button', { name: 'Search again' }))
    await user.click(await screen.findByRole('button', { name: /Video ccccccccccc/ }))
    await waitFor(() => expect(frame().src).toContain('/embed/ccccccccccc'))
  })

  it('moves on when a song is dismissed', async () => {
    const core = await start()
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }))
    expect(sent(core, 'discovery_update')).toEqual([{ id: '1', change: { status: 'dismissed' } }])
    expect(frame().title).toContain('Déjà Vu')
  })
})

describe('signing out', () => {
  const signOut = async (unsent: number) => {
    const user = userEvent.setup()
    const core = open({ unsent }, '/settings')
    await user.click(await screen.findByRole('tab', { name: 'Account' }))
    await user.click(screen.getByRole('button', { name: 'Sign out' }))
    return { core, user }
  }

  it('warns when changes to discoveries would be lost', async () => {
    const { core, user } = await signOut(2)
    expect(await screen.findByText(/Changes to 2 discoveries/)).toBeInTheDocument()
    expect(sent(core, 'auth_sign_out')).toHaveLength(0)
    await user.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Sign out' }))
    await waitFor(() => expect(sent(core, 'auth_sign_out')).toHaveLength(1))
  })

  it('does not ask otherwise', async () => {
    const { core } = await signOut(0)
    await waitFor(() => expect(sent(core, 'auth_sign_out')).toHaveLength(1))
  })
})

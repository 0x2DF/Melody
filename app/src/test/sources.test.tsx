import { QueryClientProvider } from '@tanstack/react-query'
import { render, screen, within } from '@testing-library/react'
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

const remote = mockTrack('r', { title: 'Freddie', origin: 'catalog', sourceId: 's', itemId: '1' })
const signedIn = () => mockAuth(mockUser())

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

describe('sources', () => {
  it('asks a signed-out user to sign in', async () => {
    renderAt('/settings', {})
    await userEvent.click(await screen.findByRole('tab', { name: 'Sources' }))
    const section = await screen.findByRole('region', { name: 'Sources settings' })
    expect(await within(section).findByRole('button', { name: 'Sign in' })).toBeInTheDocument()
    expect(within(section).queryByRole('button', { name: 'Add source' })).not.toBeInTheDocument()
  })

  it('adds a Subsonic server, showing the rights notice', async () => {
    const core = renderAt('/settings', { auth: signedIn() })
    await userEvent.click(await screen.findByRole('tab', { name: 'Sources' }))
    await userEvent.click(await screen.findByRole('button', { name: 'Add source' }))
    const dialog = screen.getByRole('dialog')
    expect(within(dialog).getByText(/right to use/)).toBeInTheDocument()
    await userEvent.selectOptions(within(dialog).getByLabelText('Kind'), 'subsonic')
    await userEvent.type(within(dialog).getByLabelText('Address'), 'https://music.example.test')
    await userEvent.type(within(dialog).getByLabelText('User name'), 'ann')
    await userEvent.type(within(dialog).getByLabelText('Password'), 'hunter2')
    await userEvent.click(within(dialog).getByRole('button', { name: 'Add source' }))

    expect(sent(core, 'source_add')).toEqual([
      {
        source: {
          kind: 'subsonic',
          name: undefined,
          url: 'https://music.example.test',
          auth: { type: 'basic', username: 'ann', password: 'hunter2' },
        },
      },
    ])
    const list = await screen.findByRole('list', { name: 'Sources' })
    expect(await within(list).findByText('Online')).toBeInTheDocument()
  })

  it('shows a status and removes after confirming', async () => {
    const source = mockSource('s', {
      name: 'Home NAS',
      status: 'auth_failed',
      message: 'The source refused the sign-in.',
    })
    const core = renderAt('/settings', { auth: signedIn(), sources: [source] })
    await userEvent.click(await screen.findByRole('tab', { name: 'Sources' }))
    expect(await screen.findByText('Sign-in refused')).toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: 'Remove Home NAS' }))
    expect(sent(core, 'source_remove')).toEqual([])
    await userEvent.click(screen.getByRole('button', { name: 'Remove source' }))
    expect(sent(core, 'source_remove')).toEqual([{ id: 's' }])
  })
})

describe('offline', () => {
  it('marks a source track for offline use and back', async () => {
    const core = renderAt('/search?q=Freddie', { auth: signedIn(), tracks: [remote] })
    const options = () => screen.findByRole('button', { name: 'Options for Freddie' })
    expect(await screen.findByText('Catalog source')).toBeInTheDocument()

    await userEvent.click(await options())
    await userEvent.click(screen.getByRole('menuitem', { name: 'Make available offline' }))
    expect(sent(core, 'cache_pin')).toEqual([{ refs: [{ kind: 'track', id: 'r' }] }])

    await userEvent.click(await options())
    await userEvent.click(await screen.findByRole('menuitem', { name: 'Remove offline copy' }))
    expect(sent(core, 'cache_unpin')).toHaveLength(1)
  })

  it('sets the size limit and clears after confirming', async () => {
    const core = renderAt('/settings', {})
    await userEvent.click(await screen.findByRole('tab', { name: 'Sources' }))
    const limit = await screen.findByLabelText('Size limit')
    expect(limit).toHaveDisplayValue('5 GB')
    await userEvent.selectOptions(limit, 'No limit')
    expect(sent(core, 'settings_set')).toEqual([{ key: 'cache.limitBytes', value: 0 }])

    await userEvent.click(screen.getByRole('button', { name: 'Clear offline cache' }))
    await userEvent.click(screen.getByRole('button', { name: 'Clear' }))
    expect(sent(core, 'cache_clear')).toHaveLength(1)
  })
})

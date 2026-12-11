import { QueryClientProvider } from '@tanstack/react-query'
import { act, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { createMemoryRouter, RouterProvider } from 'react-router'
import { beforeEach, describe, expect, it } from 'vitest'
import { createMockTransport, defaultSettings, mockFolder } from '../ipc/mock'
import { setTransport } from '../ipc/transport'
import { createQueryClient } from '../queryClient'
import { routes, VIEWS } from '../routes'

let core: ReturnType<typeof createMockTransport>

beforeEach(() => {
  // With a folder, the first-run screen stays out of the way.
  core = createMockTransport({ folders: [mockFolder('Music')] })
  setTransport(core.transport)
})

function renderAt(path: string) {
  const router = createMemoryRouter(routes, { initialEntries: [path] })
  render(
    <QueryClientProvider client={createQueryClient()}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  )
}

describe('app shell', () => {
  it.each(VIEWS)('has a route for $title', ({ path, title }) => {
    renderAt(path.replace(':id', '1'))
    expect(screen.getByRole('heading', { level: 1, name: title })).toBeInTheDocument()
  })

  it('saves the collapsed sidebar through IPC', async () => {
    renderAt('/')
    await userEvent.click(screen.getByRole('button', { name: 'Collapse sidebar' }))

    expect(await screen.findByRole('button', { name: 'Expand sidebar' })).toBeInTheDocument()
    expect(core.calls).toContainEqual({
      command: 'settings_set',
      args: { key: 'ui.sidebarCollapsed', value: true },
    })
  })

  it('follows settings:changed from the core', async () => {
    renderAt('/')
    await waitFor(() => expect(core.calls).toContainEqual({ command: 'settings_get' }))

    act(() => core.emit('settings:changed', { ...defaultSettings, 'ui.sidebarCollapsed': true }))

    expect(await screen.findByRole('button', { name: 'Expand sidebar' })).toBeInTheDocument()
  })

  it('keeps link styling and the active page when collapsed', async () => {
    renderAt('/search')
    await userEvent.click(screen.getByRole('button', { name: 'Collapse sidebar' }))
    await screen.findByRole('button', { name: 'Expand sidebar' })

    const search = screen.getByRole('link', { name: 'Search' })
    expect(search).toHaveAttribute('aria-current', 'page')
    expect(search).toHaveClass('text-muted', 'aria-[current=page]:text-fg')
    expect(screen.getByRole('link', { name: 'Home' })).not.toHaveAttribute('aria-current')
  })
})

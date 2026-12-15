import { QueryClientProvider } from '@tanstack/react-query'
import { act, render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { createMemoryRouter, RouterProvider } from 'react-router'
import { describe, expect, it } from 'vitest'
import { createMockTransport, mockAuth, mockFolder, mockUser, type MockLibrary } from '../ipc/mock'
import { setTransport } from '../ipc/transport'
import { createQueryClient } from '../queryClient'
import { routes } from '../routes'

function renderAt(path: string, library: Partial<MockLibrary> = {}) {
  const core = createMockTransport({ folders: [mockFolder('Music')], ...library })
  setTransport(core.transport)
  const router = createMemoryRouter(routes, { initialEntries: [path] })
  render(
    <QueryClientProvider client={createQueryClient()}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  )
  return { core, router }
}

const argsOf = (core: ReturnType<typeof createMockTransport>, name: string) =>
  core.calls.filter(({ command }) => command === name).map(({ args }) => args)

const main = () => screen.getByRole('main')
const account = async () => {
  await userEvent.click(await screen.findByRole('tab', { name: 'Account' }))
  return screen.findByRole('region', { name: 'Account settings' })
}

describe('gates', () => {
  it.each([
    ['/explore', /Discover music/],
    ['/radio', /radio stations/],
    ['/jam', /same Wi-Fi/],
  ])('shows the splash on %s when signed out', async (path, offer) => {
    renderAt(path)

    expect(await within(main()).findByText(offer)).toBeInTheDocument()
    expect(within(main()).getByRole('heading', { name: 'Sign in to use this' })).toBeInTheDocument()
  })

  it('opens the view once signed in', async () => {
    renderAt('/radio', { auth: mockAuth(mockUser()) })

    expect(await screen.findByText('This view is not built yet.')).toBeInTheDocument()
  })

  it('follows a gate raised while the app runs', async () => {
    const auth = mockAuth(mockUser())
    const { core } = renderAt('/jam', { auth })
    await screen.findByText('This view is not built yet.')

    act(() =>
      core.emit('auth:changed', {
        ...auth,
        gates: auth.gates.map((gate) => ({ ...gate, minTier: 'premium' })),
      }),
    )

    expect(screen.getByRole('heading', { name: 'Not available for your account' })).toBeVisible()
  })

  it('asks for a connection when the sign-in has gone unconfirmed too long', async () => {
    renderAt('/radio', {
      auth: mockAuth(mockUser(), { tier: 'unregistered', reachable: false }),
    })

    expect(await screen.findByRole('heading', { name: 'Connect to the internet' })).toBeVisible()
  })
})

describe('signing in', () => {
  const open = async () => {
    await userEvent.click(await within(main()).findByRole('button', { name: 'Sign in' }))
    // The header's button came first; the dialog's submits.
    return screen.findByRole('dialog', { name: 'Sign in to Melody' })
  }

  it('signs in with a password, closes and shows the profile', async () => {
    const { core } = renderAt('/')
    const dialog = await open()

    await userEvent.type(within(dialog).getByLabelText('Email'), 'ada@example.test')
    await userEvent.type(within(dialog).getByLabelText('Password'), 'password1')
    await userEvent.click(within(dialog).getByRole('button', { name: 'Sign in' }))

    expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    expect(argsOf(core, 'auth_sign_in_password')).toEqual([
      { email: 'ada@example.test', password: 'password1' },
    ])
    expect(screen.getByRole('link', { name: /Ada.*Registered/ })).toBeInTheDocument()
  })

  it('shows why a sign-in failed', async () => {
    renderAt('/')
    const dialog = await open()

    await userEvent.type(within(dialog).getByLabelText('Email'), 'ada@example.test')
    await userEvent.type(within(dialog).getByLabelText('Password'), 'wrong')
    await userEvent.click(within(dialog).getByRole('button', { name: 'Sign in' }))

    expect(within(dialog).getByRole('alert')).toHaveTextContent('Invalid login credentials')
  })

  it('says to check email after signing up or asking for a link', async () => {
    const { core } = renderAt('/')
    const dialog = await open()
    const email = within(dialog).getByLabelText('Email')
    const link = within(dialog).getByRole('button', { name: 'Email me a sign-in link' })
    expect(link).toBeDisabled()

    await userEvent.type(email, 'ada@example.test')
    await userEvent.click(link)
    expect(within(dialog).getByRole('status')).toHaveTextContent('Check your email')

    await userEvent.click(within(dialog).getByRole('button', { name: 'Create an account' }))
    await userEvent.type(within(dialog).getByLabelText('Password'), 'password1')
    await userEvent.click(within(dialog).getByRole('button', { name: 'Create account' }))
    expect(argsOf(core, 'auth_sign_up')).toHaveLength(1)
    expect(within(dialog).getByRole('status')).toHaveTextContent('Check your email')
  })

  it('hands Google to the browser', async () => {
    const { core } = renderAt('/')
    const dialog = await open()

    await userEvent.click(within(dialog).getByRole('button', { name: 'Continue with Google' }))

    expect(argsOf(core, 'auth_sign_in_google')).toHaveLength(1)
    expect(within(dialog).getByRole('status')).toHaveTextContent('your browser')
  })

  it('prompts again when the session ends', async () => {
    const { core } = renderAt('/', { auth: mockAuth(mockUser()) })
    await screen.findByRole('link', { name: /Ada.*Registered/ })

    act(() => core.emit('auth:changed', mockAuth(undefined, { sessionEnded: true })))

    expect(screen.getByRole('dialog', { name: 'Sign in to Melody' })).toHaveTextContent(
      'Your session ended.',
    )
  })

  it('says when the build has no backend', async () => {
    renderAt('/settings', { auth: mockAuth(undefined, { configured: false }) })

    expect(await account()).toHaveTextContent('Accounts are not set up in this build of Melody.')
  })
})

describe('account settings', () => {
  const signedIn = () => renderAt('/settings', { auth: mockAuth(mockUser()) })

  it('saves a new display name', async () => {
    const { core } = signedIn()
    const section = await account()
    const save = await within(section).findByRole('button', { name: 'Save' })
    expect(save).toBeDisabled()

    const name = within(section).getByLabelText('Display name')
    await userEvent.clear(name)
    await userEvent.type(name, 'Grace')
    await userEvent.click(save)

    expect(argsOf(core, 'account_update')).toEqual([{ displayName: 'Grace' }])
    expect(screen.getByRole('link', { name: /Grace/ })).toBeInTheDocument()
  })

  it('signs out', async () => {
    const { core } = signedIn()

    await userEvent.click(await within(await account()).findByRole('button', { name: 'Sign out' }))

    expect(argsOf(core, 'auth_sign_out')).toHaveLength(1)
    expect(await account()).toHaveTextContent('You are not signed in.')
  })

  it('deletes the account only after confirming', async () => {
    const { core } = signedIn()
    await userEvent.click(
      await within(await account()).findByRole('button', { name: 'Delete account' }),
    )
    const dialog = screen.getByRole('dialog', { name: 'Delete your account?' })
    expect(argsOf(core, 'account_delete')).toHaveLength(0)

    await userEvent.click(within(dialog).getByRole('button', { name: 'Delete account' }))

    expect(argsOf(core, 'account_delete')).toHaveLength(1)
  })

  it('says when the backend is out of reach', async () => {
    renderAt('/settings', { auth: mockAuth(mockUser(), { reachable: false }) })

    expect(await account()).toHaveTextContent('online features are unavailable')
  })
})

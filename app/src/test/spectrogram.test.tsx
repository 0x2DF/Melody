import { QueryClientProvider } from '@tanstack/react-query'
import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { StrictMode } from 'react'
import { createMemoryRouter, RouterProvider } from 'react-router'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { palette, parseHex, pixels, themeStops } from '../components/spectrogramColors'
import { createMockTransport, mockFolder, mockTrack } from '../ipc/mock'
import { BINS, parseSpectrogram } from '../ipc/spectrogram'
import { setTransport, type Transport } from '../ipc/transport'
import { createQueryClient } from '../queryClient'
import { routes } from '../routes'
import { useUiStore } from '../stores/ui'

function renderSongs(change: (transport: Transport) => Transport = (transport) => transport) {
  const core = createMockTransport({ folders: [mockFolder('Music')], tracks: [mockTrack('1')] })
  setTransport(change(core.transport))
  const router = createMemoryRouter(routes, { initialEntries: ['/library/songs'] })
  // Strict, as `main.tsx` is: a development build runs every effect twice.
  render(
    <StrictMode>
      <QueryClientProvider client={createQueryClient()}>
        <RouterProvider router={router} />
      </QueryClientProvider>
    </StrictMode>,
  )
  return core
}

async function open() {
  await userEvent.click(await screen.findByRole('button', { name: 'Options for Track 1' }))
  await userEvent.click(screen.getByRole('menuitem', { name: 'View spectrogram' }))
}

beforeEach(() => {
  useUiStore.setState({ spectrogramTrack: null, spectrogramView: 'normal' })
  // jsdom draws nothing.
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null)
})

describe('the spectrogram', () => {
  it('is drawn for a local file, in either of two views', async () => {
    const core = renderSongs()
    await open()

    expect(await screen.findByRole('img', { name: 'Spectrogram' })).toBeInTheDocument()
    expect(screen.getByText('MP3 320 · 48,000 Hz · 2 channels · window 2048, Hann')).toBeVisible()
    expect(screen.getByText('20 kHz')).toBeInTheDocument()
    expect(screen.getByRole('radio', { name: 'Normal' })).toBeChecked()

    await userEvent.click(screen.getByRole('radio', { name: 'Theme' }))

    expect(screen.getByRole('radio', { name: 'Theme' })).toBeChecked()
    expect(core.calls.filter((call) => call.command === 'spectrogram_get')).toHaveLength(1)
    await userEvent.click(screen.getByRole('button', { name: 'Close' }))
    expect(core.calls.map((call) => call.command)).not.toContain('spectrogram_cancel')
  })

  it('is not cancelled while its dialog stays open', async () => {
    const core = renderSongs((transport) => ({
      ...transport,
      invoke: <T,>(command: string, args?: Record<string, unknown>) => {
        const answer = transport.invoke<T>(command, args)
        return command === 'spectrogram_get' ? new Promise<T>(() => {}) : answer
      },
    }))
    await open()
    expect(await screen.findByRole('progressbar', { name: 'Analysing' })).toBeInTheDocument()

    expect(core.calls.map((call) => call.command)).not.toContain('spectrogram_cancel')
  })

  it('stops the analysis when closed before it is done', async () => {
    const core = renderSongs((transport) => ({
      ...transport,
      invoke: <T,>(command: string, args?: Record<string, unknown>) => {
        const answer = transport.invoke<T>(command, args)
        return command === 'spectrogram_get' ? new Promise<T>(() => {}) : answer
      },
    }))
    await open()
    expect(await screen.findByRole('progressbar', { name: 'Analysing' })).toBeInTheDocument()

    await userEvent.click(screen.getByRole('button', { name: 'Close' }))

    const asked = core.calls.find((call) => call.command === 'spectrogram_get')
    await waitFor(() =>
      expect(core.calls).toContainEqual({
        command: 'spectrogram_cancel',
        args: { request: asked?.args?.request },
      }),
    )
  })
})

describe('spectrogram colours', () => {
  it('reads the levels that follow the header', () => {
    const bytes = new ArrayBuffer(12 + BINS * 2)
    new DataView(bytes).setUint32(0, 44_100, true)
    expect(parseSpectrogram(bytes)).toMatchObject({ sampleRate: 44_100, columns: 2 })
  })

  it('runs from the panel colour to the text colour in the theme view', () => {
    const tokens: Record<string, string> = {
      '--melody-panel': '#f6efe0',
      '--melody-accent': '#7c2d0e',
      '--melody-text': ' #2b2320',
    }
    const colors = palette(themeStops({ getPropertyValue: (name) => tokens[name] ?? '' }))
    expect([...colors.slice(0, 3)]).toEqual([0xf6, 0xef, 0xe0])
    expect([...colors.slice(-3)]).toEqual([0x2b, 0x23, 0x20])
    expect(parseHex('#fff', [0, 0, 0])).toEqual([255, 255, 255])
    expect(parseHex('red', [1, 2, 3])).toEqual([1, 2, 3])
  })

  it('draws the highest frequency at the top', () => {
    const levels = new Uint8Array(BINS)
    levels[BINS - 1] = 255
    const colors = palette([
      [0, [0, 0, 0]],
      [1, [255, 255, 255]],
    ])
    const drawn = pixels(
      { sampleRate: 48_000, channels: 1, durationMs: 1, columns: 1, levels },
      colors,
    )
    expect(drawn[0]).toBe(255)
    expect(drawn[drawn.length - 4]).toBe(0)
  })
})

import '@testing-library/jest-dom/vitest'
import { cleanup } from '@testing-library/react'
import { afterEach } from 'vitest'
import { forgetPresses } from '../once'
import { usePlayerStore } from '../stores/player'
import { useQueueStore } from '../stores/queue'
import { useScanStore } from '../stores/scan'
import { useSearchStore } from '../stores/search'
import { useSessionStore } from '../stores/session'
import { useUiStore } from '../stores/ui'

// Radix measures elements, which jsdom does not support.
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
}

// Virtualised lists render nothing in a viewport with no size.
Object.defineProperties(HTMLElement.prototype, {
  clientHeight: { configurable: true, get: () => 800 },
  clientWidth: { configurable: true, get: () => 1200 },
})

// Current WebViews return a promise from scrolling.
HTMLElement.prototype.scrollTo = (() => Promise.resolve()) as typeof HTMLElement.prototype.scrollTo

afterEach(() => {
  cleanup()
  forgetPresses()
  useScanStore.setState(useScanStore.getInitialState())
  useSearchStore.setState(useSearchStore.getInitialState())
  useSessionStore.setState(useSessionStore.getInitialState())
  useUiStore.setState(useUiStore.getInitialState())
  usePlayerStore.setState(usePlayerStore.getInitialState())
  useQueueStore.setState(useQueueStore.getInitialState())
})

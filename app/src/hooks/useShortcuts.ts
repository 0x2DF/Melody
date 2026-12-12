import { useEffect } from 'react'
import { next, previous, seek, setVolume, toggle } from '../ipc/player'
import { run } from '../run'
import { usePlayerStore } from '../stores/player'

const SEEK_MS = 10_000
const VOLUME_STEP = 0.05

/** What the handler below does, as Settings lists it. */
export const SHORTCUTS = [
  { keys: ['Space'], action: 'Play or pause' },
  { keys: ['Ctrl + Right', 'Ctrl + Left'], action: 'Next or previous track' },
  {
    keys: ['Shift + Right', 'Shift + Left'],
    action: `Seek ${SEEK_MS / 1000} seconds forward or back`,
  },
  {
    keys: ['Ctrl + Up', 'Ctrl + Down'],
    action: `Volume up or down ${Math.round(VOLUME_STEP * 100)}%`,
  },
]

const TYPING =
  'textarea, select, [contenteditable="true"], input:not([type="checkbox"], [type="radio"], [type="range"])'
/** Things Space operates when the keyboard has focused them. */
const OPERABLE = 'button, a, input, [role="button"]'

/**
 * Space plays or pauses, Ctrl with left and right changes track, Shift with
 * them seeks, and Ctrl with up and down changes the volume.
 */
export function useShortcuts() {
  useEffect(() => {
    // A button clicked with the mouse keeps focus, but Space still means play.
    let clicked: Element | null = null
    const onPointer = (event: PointerEvent) => {
      clicked = event.target instanceof Element ? event.target.closest(OPERABLE) : null
    }

    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Tab') clicked = null
      const { player, positionMs } = usePlayerStore.getState()
      const target = event.target instanceof Element ? event.target : document.body
      if (event.defaultPrevented || !player?.current || event.altKey || event.metaKey) return
      if (target.closest(`${TYPING}, [role="menu"], [role="dialog"]`)) return
      const { ctrlKey: ctrl, shiftKey: shift } = event
      const turn = (by: number) => {
        const volume = (player.muted ? 0 : player.volume) + by
        run(setVolume(Math.round(Math.min(1, Math.max(0, volume)) * 100) / 100))
      }

      let action: (() => void) | undefined
      if (event.code === 'Space' && !ctrl && !shift) {
        const focused = target.closest(OPERABLE)
        if (focused && focused !== clicked) return
        action = () => {
          if (!event.repeat) run(toggle())
        }
      } else if (ctrl && !shift) {
        if (event.key === 'ArrowRight') action = () => run(next())
        if (event.key === 'ArrowLeft') action = () => run(previous())
        if (event.key === 'ArrowUp') action = () => turn(VOLUME_STEP)
        if (event.key === 'ArrowDown') action = () => turn(-VOLUME_STEP)
      } else if (shift && !ctrl) {
        if (event.key === 'ArrowRight') action = () => run(seek(positionMs + SEEK_MS))
        if (event.key === 'ArrowLeft') action = () => run(seek(positionMs - SEEK_MS))
      }
      if (action) {
        event.preventDefault()
        action()
      }
    }

    window.addEventListener('pointerdown', onPointer, true)
    window.addEventListener('keydown', onKey)
    return () => {
      window.removeEventListener('pointerdown', onPointer, true)
      window.removeEventListener('keydown', onKey)
    }
  }, [])
}

/** Presses this close to the one before belong to the same burst. */
const BURST_MS = 400

const pressed = new Map<string, number>()
const running = new Set<string>()

/**
 * Runs an action once for a burst of presses, and not again while it is still
 * under way. For actions where a second press is a slip; stepping controls
 * such as next and previous count every press.
 */
export function once(key: string, action: () => Promise<unknown>) {
  const now = performance.now()
  const last = pressed.get(key)
  pressed.set(key, now)
  if (running.has(key) || (last !== undefined && now - last < BURST_MS)) return
  running.add(key)
  void action().finally(() => running.delete(key))
}

/** For tests, which press the same things one after another. */
export function forgetPresses() {
  pressed.clear()
  running.clear()
}

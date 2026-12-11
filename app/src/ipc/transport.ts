import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

export type Unlisten = () => void

/** How the UI reaches the core. Tests replace it with a mock. */
export interface Transport {
  invoke<T>(command: string, args?: Record<string, unknown>): Promise<T>
  listen<T>(event: string, handler: (payload: T) => void): Promise<Unlisten>
}

const tauri: Transport = {
  invoke: (command, args) => invoke(command, args),
  listen: <T>(event: string, handler: (payload: T) => void) =>
    listen<T>(event, ({ payload }) => handler(payload)),
}

let current: Transport = tauri

export const transport = () => current

export function setTransport(next: Transport) {
  current = next
}

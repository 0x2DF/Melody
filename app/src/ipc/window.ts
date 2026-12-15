import { getCurrentWindow } from '@tauri-apps/api/window'

// The window is asked for on each call, so a page outside Tauri only fails when
// a window button is pressed.
export const windowMinimize = async () => getCurrentWindow().minimize()

export const windowClose = async () => getCurrentWindow().close()

export const windowIsFullscreen = async () => getCurrentWindow().isFullscreen()

export const windowSetFullscreen = async (fullscreen: boolean) =>
  getCurrentWindow().setFullscreen(fullscreen)

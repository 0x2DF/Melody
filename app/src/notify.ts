import toast from 'react-hot-toast'
import { toAppError } from './ipc/errors'

/**
 * Toasts report what happened to an action when the screen does not already
 * show it. The message is the id, so a failure that repeats is shown once.
 */
export function showError(error: unknown) {
  const { message } = toAppError(error)
  toast.error(message, { id: message, duration: 6000 })
}

export const showSuccess = (message: string) => void toast.success(message, { id: message })

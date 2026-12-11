import toast from 'react-hot-toast'
import { toAppError } from './ipc/errors'

/** Sends a command, showing what the core says if it refuses. */
export const run = (command: Promise<unknown>) =>
  void command.catch((error: unknown) => toast.error(toAppError(error).message))

import { showError } from './notify'

/** Sends a command, showing what the core says if it refuses. */
export const run = (command: Promise<unknown>) => void command.catch(showError)

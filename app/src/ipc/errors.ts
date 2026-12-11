import type { AppError } from './generated/AppError'

export type { AppError }

export function toAppError(error: unknown): AppError {
  if (typeof error === 'object' && error !== null && 'code' in error && 'message' in error) {
    return error as AppError
  }
  return { code: 'UNKNOWN', message: 'Something went wrong.', retryable: false }
}

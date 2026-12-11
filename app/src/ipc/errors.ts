/** Mirrors the core's `AppError` (SDS §11). */
export interface AppError {
  code: string
  message: string
  details?: unknown
  retryable: boolean
}

export function toAppError(error: unknown): AppError {
  if (typeof error === 'object' && error !== null && 'code' in error && 'message' in error) {
    return error as AppError
  }
  return { code: 'UNKNOWN', message: 'Something went wrong.', details: error, retryable: false }
}

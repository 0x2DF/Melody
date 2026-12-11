import { toAppError } from '../ipc/errors'

/** The loading or failed state of a view's data. */
export function ViewState({ error }: { error: unknown }) {
  return error ? (
    <p role="alert" className="text-danger px-6">
      {toAppError(error).message}
    </p>
  ) : (
    <p role="status" className="text-muted px-6">
      Loading…
    </p>
  )
}

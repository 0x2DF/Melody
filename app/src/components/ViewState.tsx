import { toAppError } from '../ipc/errors'
import { Button } from './Button'

/** The loading or failed state of a view's data. */
export function ViewState({ error, onRetry }: { error: unknown; onRetry: () => unknown }) {
  return error ? (
    <div className="flex flex-col items-start gap-2 px-6">
      <p role="alert" className="text-danger">
        {toAppError(error).message}
      </p>
      <Button variant="ghost" className="px-0" onClick={() => void onRetry()}>
        Try again
      </Button>
    </div>
  ) : (
    <p role="status" className="text-muted px-6">
      Loading…
    </p>
  )
}

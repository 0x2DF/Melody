import { useAddFolder } from '../useLibrary'
import { Button } from './Button'

/** What a library view shows when there are no scan folders. */
export function EmptyLibrary() {
  const addFolder = useAddFolder()
  return (
    <div className="flex flex-col items-start gap-3 px-6">
      <p className="text-muted">Your library is empty. Add a folder with music in it.</p>
      <Button onClick={() => addFolder.mutate()} disabled={addFolder.isPending}>
        Add folder
      </Button>
    </div>
  )
}

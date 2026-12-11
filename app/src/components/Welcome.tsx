import { plural } from '../format'
import type { ScanFolder } from '../ipc/library'
import { useUiStore } from '../stores/ui'
import { useAddFolder, useFolders } from '../useLibrary'
import { Box } from './Box'
import { Button } from './Button'
import { ScanProgress } from './ScanProgress'

function status(folder: ScanFolder) {
  if (folder.lastScanAt === undefined) return 'Looking for music…'
  if (folder.trackCount === 0) return 'No supported audio files here. Choose another folder.'
  return plural(folder.trackCount, 'track')
}

/** The first-run screen: choose folders, one pick at a time. */
export function Welcome() {
  const folders = useFolders().data ?? []
  const addFolder = useAddFolder()
  const close = () => useUiStore.getState().setWelcome('closed')

  return (
    <main className="flex h-full items-center justify-center p-6">
      <Box className="flex max-h-full w-full max-w-lg flex-col gap-4 overflow-y-auto p-8">
        <h1 className="text-3xl font-bold">Welcome to Melody</h1>
        <p className="text-muted">
          Choose the folders that hold your music. Melody plays the files where they are and never
          changes them.
        </p>
        {folders.length > 0 && (
          <ul aria-label="Chosen folders" className="flex flex-col gap-2">
            {folders.map((folder) => (
              <li key={folder.id} className="bg-elevated rounded-md px-3 py-2">
                <p className="truncate font-semibold" title={folder.path}>
                  {folder.displayName}
                </p>
                <p className="text-muted text-sm">{status(folder)}</p>
              </li>
            ))}
          </ul>
        )}
        <ScanProgress />
        <div className="flex gap-3">
          <Button onClick={() => addFolder.mutate()} disabled={addFolder.isPending}>
            {folders.length === 0 ? 'Choose music folders' : 'Add another folder'}
          </Button>
          <Button variant="ghost" onClick={close}>
            {folders.length === 0 ? 'Skip for now' : 'Continue'}
          </Button>
        </div>
      </Box>
    </main>
  )
}

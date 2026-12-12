import { useMutation } from '@tanstack/react-query'
import { useEffect, useState, type FormEvent } from 'react'
import { plural } from '../format'
import { toAppError } from '../ipc/errors'
import { onCoreEvent } from '../ipc/events'
import { manifestGenerate, type ManifestProgress } from '../ipc/sources'
import { showSuccess } from '../notify'
import { useAccess } from '../stores/session'
import { Button } from './Button'
import { Input } from './Input'
import { Modal } from './Modal'

interface Folder {
  folderId: string
  path: string
}

function ManifestForm({ folderId, path, onDone }: Folder & { onDone: () => void }) {
  const [baseUrl, setBaseUrl] = useState('')
  const [artwork, setArtwork] = useState(true)
  const [progress, setProgress] = useState<ManifestProgress>()
  useEffect(() => {
    const subscription = onCoreEvent('manifest:progress', setProgress)
    return () => void subscription.then((unlisten) => unlisten())
  }, [])
  const generate = useMutation({
    mutationFn: () =>
      manifestGenerate({ folderId, path, baseUrl: baseUrl.trim() || undefined, artwork }),
    onSuccess: (summary) => {
      // Null means the folder picker was cancelled.
      if (!summary) return
      showSuccess(`Wrote a manifest of ${plural(summary.tracks, 'track')}.`)
      onDone()
    },
  })
  const submit = (event: FormEvent) => {
    event.preventDefault()
    setProgress(undefined)
    generate.mutate()
  }

  return (
    <form onSubmit={submit} className="flex flex-col gap-3">
      <label className="flex flex-col gap-1 text-sm font-semibold">
        Base address (optional)
        <Input
          aria-label="Base address"
          type="url"
          placeholder="https://example.com/music/"
          value={baseUrl}
          onChange={(event) => setBaseUrl(event.target.value)}
        />
        <span className="text-muted font-normal">
          Where this folder will be served from. Without it, addresses are relative to the manifest,
          so save it in or above the folder.
        </span>
      </label>
      <label className="flex items-center gap-3 text-sm">
        <input
          type="checkbox"
          checked={artwork}
          onChange={(event) => setArtwork(event.target.checked)}
          className="accent-accent size-4"
        />
        Include cover art
      </label>
      {generate.isPending && progress && (
        <p role="status" className="text-muted text-sm">
          {progress.processed} of {plural(progress.total, 'track')}
        </p>
      )}
      {generate.error && (
        <p role="alert" className="text-sm">
          {toAppError(generate.error).message}
        </p>
      )}
      <Button type="submit" className="self-end" disabled={generate.isPending}>
        Choose where to save
      </Button>
    </form>
  )
}

/** Writes a manifest for a library folder, so the user can host it. */
export function ManifestButton({ folderId, path }: Folder) {
  const allowed = useAccess('manifest_generation')
  const [open, setOpen] = useState(false)
  if (!allowed) return null
  return (
    <>
      <Button variant="ghost" onClick={() => setOpen(true)}>
        Make manifest
      </Button>
      <Modal
        open={open}
        onOpenChange={setOpen}
        title="Make a manifest"
        description="Lists this folder so another device can stream it once you host it. No audio is copied or uploaded."
      >
        <ManifestForm folderId={folderId} path={path} onDone={() => setOpen(false)} />
      </Modal>
    </>
  )
}

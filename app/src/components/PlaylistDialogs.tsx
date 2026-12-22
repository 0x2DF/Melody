import { useState, type FormEvent } from 'react'
import { useNavigate } from 'react-router'
import { plural } from '../format'
import {
  playlistAdd,
  playlistCreate,
  playlistUpdate,
  queueSaveAsPlaylist,
  type Playlist,
} from '../ipc/playlists'
import { showError, showSuccess } from '../notify'
import { useUiStore, type DuplicateAdd, type PlaylistDialog } from '../stores/ui'
import { addSongs } from './addSongs'
import { Button } from './Button'
import { Input } from './Input'
import { Modal } from './Modal'

function Form({
  initial,
  submitLabel,
  withDescription,
  onSubmit,
}: {
  initial?: { name: string; description?: string }
  submitLabel: string
  withDescription: boolean
  onSubmit: (name: string, description: string) => Promise<void>
}) {
  const [name, setName] = useState(initial?.name ?? '')
  const [description, setDescription] = useState(initial?.description ?? '')
  const [busy, setBusy] = useState(false)
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (busy) return
    setBusy(true)
    onSubmit(name, description)
      .catch(showError)
      .finally(() => setBusy(false))
  }
  return (
    <form onSubmit={submit} className="flex flex-col gap-3">
      <Input
        aria-label="Name"
        placeholder="Name"
        autoFocus
        maxLength={200}
        value={name}
        onChange={(event) => setName(event.target.value)}
      />
      {withDescription && (
        <Input
          aria-label="Description"
          placeholder="Description (optional)"
          maxLength={2000}
          value={description}
          onChange={(event) => setDescription(event.target.value)}
        />
      )}
      <div className="flex justify-end">
        <Button type="submit" disabled={busy || name.trim() === ''}>
          {submitLabel}
        </Button>
      </div>
    </form>
  )
}

function CreateForm({ dialog, close }: { dialog: PlaylistDialog; close: () => void }) {
  const navigate = useNavigate()
  const create = async (name: string, description: string) => {
    if (dialog.fromQueue) {
      const saved = await queueSaveAsPlaylist(name)
      showSuccess(`Saved the queue as “${saved.name}”.`)
      close()
      return
    }
    const playlist = await playlistCreate(name, description || undefined)
    close()
    if (!dialog.scope) {
      void navigate(`/playlist/${playlist.id}`)
      return
    }
    // The playlist exists even if its first tracks cannot be added.
    try {
      const count = await playlistAdd(playlist.id, dialog.scope)
      showSuccess(`Added ${plural(count, 'song')} to “${playlist.name}”.`)
    } catch (error) {
      showError(error)
    }
  }
  return (
    <Form
      submitLabel={dialog.fromQueue ? 'Save' : 'Create'}
      withDescription={!dialog.fromQueue}
      onSubmit={create}
    />
  )
}

/** The dialog behind every "new playlist" and "save queue as playlist" action. */
export function CreatePlaylistModal() {
  const dialog = useUiStore((state) => state.playlistDialog)
  const setDialog = useUiStore((state) => state.setPlaylistDialog)
  return (
    <Modal
      open={dialog !== null}
      onOpenChange={(open) => !open && setDialog(null)}
      title={dialog?.fromQueue ? 'Save queue as playlist' : 'New playlist'}
    >
      {dialog && <CreateForm dialog={dialog} close={() => setDialog(null)} />}
    </Modal>
  )
}

export function EditPlaylistModal({
  playlist,
  open,
  onOpenChange,
}: {
  playlist: Playlist
  open: boolean
  onOpenChange: (open: boolean) => void
}) {
  return (
    <Modal open={open} onOpenChange={onOpenChange} title="Edit details">
      <Form
        initial={playlist}
        submitLabel="Save"
        withDescription
        onSubmit={async (name, description) => {
          await playlistUpdate(playlist.id, { name, description })
          onOpenChange(false)
        }}
      />
    </Modal>
  )
}

function held({ count, total, playlist }: DuplicateAdd) {
  const where = `already in “${playlist.name}”.`
  if (total === 1) return `This song is ${where}`
  if (count === total) return `All ${plural(total, 'song')} are ${where}`
  return `${count.toLocaleString()} of ${plural(total, 'song')} ${count === 1 ? 'is' : 'are'} ${where}`
}

/** Asks what to do when a playlist already holds what is being added. */
export function DuplicateSongsModal() {
  const pending = useUiStore((state) => state.duplicateAdd)
  const setPending = useUiStore((state) => state.setDuplicateAdd)
  const add = (skipHeld: boolean) => {
    if (!pending) return
    setPending(null)
    addSongs(pending.playlist, pending.scope, skipHeld).catch(showError)
  }
  return (
    <Modal
      open={pending !== null}
      onOpenChange={(open) => !open && setPending(null)}
      title="Already added"
      description={pending ? held(pending) : undefined}
    >
      <div className="flex justify-end gap-2">
        <Button variant="ghost" onClick={() => setPending(null)}>
          Cancel
        </Button>
        {pending && pending.count < pending.total && (
          <Button variant="ghost" onClick={() => add(true)}>
            Skip {pending.count === 1 ? 'it' : 'them'}
          </Button>
        )}
        <Button onClick={() => add(false)}>Add anyway</Button>
      </div>
    </Modal>
  )
}

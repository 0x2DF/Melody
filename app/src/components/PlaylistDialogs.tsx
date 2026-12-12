import { useState, type FormEvent } from 'react'
import toast from 'react-hot-toast'
import { useNavigate } from 'react-router'
import { plural } from '../format'
import { toAppError } from '../ipc/errors'
import {
  playlistAdd,
  playlistCreate,
  playlistUpdate,
  queueSaveAsPlaylist,
  type Playlist,
} from '../ipc/playlists'
import { useUiStore, type PlaylistDialog } from '../stores/ui'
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
      .catch((error: unknown) => toast.error(toAppError(error).message))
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
      toast.success(`Saved the queue as “${saved.name}”.`)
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
      toast.success(`Added ${plural(count, 'song')} to “${playlist.name}”.`)
    } catch (error) {
      toast.error(toAppError(error).message)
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

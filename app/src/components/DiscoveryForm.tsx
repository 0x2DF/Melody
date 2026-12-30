import { useState, type FormEvent } from 'react'
import { discoveryAdd, discoveryUpdate, type Discovery } from '../ipc/discoveries'
import { showError, showSuccess } from '../notify'
import { Button } from './Button'
import { Input } from './Input'
import { Modal } from './Modal'

const FIELDS = [
  { name: 'title', label: 'Title', max: 300 },
  { name: 'artist', label: 'Artist', max: 300 },
  { name: 'album', label: 'Album', max: 300 },
  { name: 'genre', label: 'Genre', max: 100 },
  { name: 'video', label: 'YouTube link', max: 2000 },
  { name: 'referenceUrl', label: 'Reference link (https)', max: 2000 },
  { name: 'note', label: 'Note', max: 2000 },
] as const

type Values = Record<(typeof FIELDS)[number]['name'], string>

const valuesOf = (song?: Discovery): Values => ({
  title: song?.title ?? '',
  artist: song?.artist ?? '',
  album: song?.album ?? '',
  genre: song?.genre ?? '',
  video: song?.videoId ? `https://youtu.be/${song.videoId}` : '',
  referenceUrl: song?.referenceUrl ?? '',
  note: song?.note ?? '',
})

function Form({ song, genres, close }: { song?: Discovery; genres: string[]; close: () => void }) {
  const [initial] = useState(() => valuesOf(song))
  const [values, setValues] = useState(initial)
  const [busy, setBusy] = useState(false)
  const save = async () => {
    // Only what was edited, so a change made elsewhere meanwhile is kept.
    const change = Object.fromEntries(
      Object.entries(values).filter(([name, value]) => value !== initial[name as keyof Values]),
    )
    if (song) await discoveryUpdate(song.id, change)
    else {
      await discoveryAdd(change)
      showSuccess('Added to your discoveries.')
    }
    close()
  }
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (busy) return
    setBusy(true)
    save()
      .catch(showError)
      .finally(() => setBusy(false))
  }
  return (
    <form onSubmit={submit} className="flex flex-col gap-3">
      {FIELDS.map(({ name, label, max }) => {
        const props = {
          maxLength: max,
          value: values[name],
          onChange: (event: { target: { value: string } }) =>
            setValues({ ...values, [name]: event.target.value }),
        }
        return (
          <label key={name} className="flex flex-col gap-1 text-sm">
            {label}
            {name === 'note' ? (
              <textarea
                rows={3}
                className="border-control bg-elevated text-fg w-full rounded-md border px-3 py-2 text-sm"
                {...props}
              />
            ) : (
              <Input
                autoFocus={name === 'title'}
                list={name === 'genre' ? 'discovery-genres' : undefined}
                {...props}
              />
            )}
          </label>
        )
      })}
      <datalist id="discovery-genres">
        {genres.map((genre) => (
          <option key={genre} value={genre} />
        ))}
      </datalist>
      <div className="flex justify-end">
        <Button
          type="submit"
          disabled={busy || (values.title.trim() === '' && values.artist.trim() === '')}
        >
          {song ? 'Save' : 'Add'}
        </Button>
      </div>
    </form>
  )
}

/** Adds a song, or edits `song`. */
export function DiscoveryModal({
  open,
  song,
  genres,
  close,
}: {
  open: boolean
  song?: Discovery
  genres: string[]
  close: () => void
}) {
  return (
    <Modal
      open={open}
      onOpenChange={(next) => !next && close()}
      title={song ? 'Edit song' : 'Add a song'}
    >
      <Form song={song} genres={genres} close={close} />
    </Modal>
  )
}

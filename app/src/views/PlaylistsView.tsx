import toast from 'react-hot-toast'
import { IoAdd, IoDownloadOutline } from 'react-icons/io5'
import { useNavigate } from 'react-router'
import { Button } from '../components/Button'
import { CardGrid, type Card } from '../components/CardGrid'
import { Header } from '../components/Header'
import { ViewState } from '../components/ViewState'
import { plural } from '../format'
import { toAppError } from '../ipc/errors'
import { playlistImport } from '../ipc/playlists'
import { useUiStore } from '../stores/ui'
import { usePlaylists } from '../usePlaylists'

function Playlists() {
  const navigate = useNavigate()
  const playlists = usePlaylists()
  const setDialog = useUiStore((state) => state.setPlaylistDialog)
  if (!playlists.data) return <ViewState error={playlists.error} />

  const cards: Card[] = playlists.data.map((playlist) => ({
    id: playlist.id,
    to: `/playlist/${playlist.id}`,
    title: playlist.name,
    subtitle: plural(playlist.entryCount, 'song'),
    scope: { kind: 'playlist', id: playlist.id },
  }))

  const importPlaylist = () => {
    playlistImport()
      .then((imported) => {
        if (!imported) return
        const missing = imported.unavailable
          ? ` ${plural(imported.unavailable, 'song')} could not be found and are marked unavailable.`
          : ''
        toast.success(`Imported ${plural(imported.imported, 'song')}.${missing}`)
        void navigate(`/playlist/${imported.playlist.id}`)
      })
      .catch((error: unknown) => toast.error(toAppError(error).message))
  }

  return (
    <>
      <div className="flex items-center gap-2 px-6 pb-4">
        <Button className="flex items-center gap-2" onClick={() => setDialog({})}>
          <IoAdd aria-hidden /> New playlist
        </Button>
        <Button variant="ghost" className="flex items-center gap-2" onClick={importPlaylist}>
          <IoDownloadOutline aria-hidden /> Import playlist
        </Button>
      </div>
      <CardGrid label="Playlists" cards={cards} />
    </>
  )
}

export function PlaylistsView() {
  return (
    <>
      <Header title="Playlists" />
      <Playlists />
    </>
  )
}

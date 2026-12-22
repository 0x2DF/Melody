import * as Menu from '@radix-ui/react-dropdown-menu'
import { IoAdd, IoCheckmark } from 'react-icons/io5'
import type { PlayScope } from '../ipc/player'
import { playlistMatches, type Playlist } from '../ipc/playlists'
import { showError } from '../notify'
import { once } from '../once'
import { useUiStore } from '../stores/ui'
import { usePlaylistMatches, usePlaylists } from '../usePlaylists'
import { addSongs } from './addSongs'
import { IconButton } from './IconButton'
import { menuContent, menuItem } from './menuStyles'

/** Adds at once, unless the playlist holds some of the songs: then it asks. */
function add(playlist: Playlist, scope: PlayScope) {
  once(`add:${playlist.id}:${JSON.stringify(scope)}`, () =>
    playlistMatches(scope)
      .then(({ total, playlists }) => {
        const held = playlists.find((match) => match.id === playlist.id)
        if (!held) return addSongs(playlist, scope)
        useUiStore.getState().setDuplicateAdd({ playlist, scope, count: held.count, total })
      })
      .catch(showError),
  )
}

/** The playlists that tracks can be added to, as menu items. */
export function PlaylistChoices({ scope }: { scope: PlayScope }) {
  const playlists = usePlaylists().data
  const setDialog = useUiStore((state) => state.setPlaylistDialog)
  const held = new Set(usePlaylistMatches(scope).data?.playlists.map((match) => match.id))
  const mine = playlists?.filter((playlist) => playlist.kind === 'user') ?? []
  return (
    <>
      <Menu.Item className={menuItem} onSelect={() => setDialog({ scope })}>
        New playlist…
      </Menu.Item>
      {mine.length > 0 && <Menu.Separator className="bg-panel my-1 h-px" />}
      {mine.map((playlist) => (
        <Menu.Item key={playlist.id} className={menuItem} onSelect={() => add(playlist, scope)}>
          <span className="flex items-center gap-2">
            <span className="block max-w-64 flex-1 truncate">{playlist.name}</span>
            {held.has(playlist.id) && (
              <>
                <IoCheckmark aria-hidden className="text-accent shrink-0" />
                <span className="sr-only">, already added</span>
              </>
            )}
          </span>
        </Menu.Item>
      ))}
    </>
  )
}

/** A button that opens the list of playlists to add tracks to. */
export function AddToPlaylistButton({ scope, disabled }: { scope: PlayScope; disabled?: boolean }) {
  return (
    <Menu.Root modal={false}>
      <Menu.Trigger asChild>
        <IconButton label="Add to playlist" icon={IoAdd} disabled={disabled} />
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Content
          align="end"
          sideOffset={4}
          className={`${menuContent} max-h-80 overflow-y-auto`}
        >
          <PlaylistChoices scope={scope} />
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  )
}

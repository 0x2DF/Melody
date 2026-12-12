import * as Menu from '@radix-ui/react-dropdown-menu'
import { IoAdd } from 'react-icons/io5'
import { plural } from '../format'
import type { PlayScope } from '../ipc/player'
import { playlistAdd, type Playlist } from '../ipc/playlists'
import { showError, showSuccess } from '../notify'
import { once } from '../once'
import { useUiStore } from '../stores/ui'
import { usePlaylists } from '../usePlaylists'
import { IconButton } from './IconButton'
import { menuContent, menuItem } from './menuStyles'

function add(playlist: Playlist, scope: PlayScope) {
  once(`add:${playlist.id}:${JSON.stringify(scope)}`, () =>
    playlistAdd(playlist.id, scope)
      .then((count) => showSuccess(`Added ${plural(count, 'song')} to “${playlist.name}”.`))
      .catch(showError),
  )
}

/** The playlists that tracks can be added to, as menu items. */
export function PlaylistChoices({ scope }: { scope: PlayScope }) {
  const playlists = usePlaylists().data
  const setDialog = useUiStore((state) => state.setPlaylistDialog)
  const mine = playlists?.filter((playlist) => playlist.kind === 'user') ?? []
  return (
    <>
      <Menu.Item className={menuItem} onSelect={() => setDialog({ scope })}>
        New playlist…
      </Menu.Item>
      {mine.length > 0 && <Menu.Separator className="bg-panel my-1 h-px" />}
      {mine.map((playlist) => (
        <Menu.Item key={playlist.id} className={menuItem} onSelect={() => add(playlist, scope)}>
          <span className="block max-w-64 truncate">{playlist.name}</span>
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

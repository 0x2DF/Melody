import * as Menu from '@radix-ui/react-dropdown-menu'
import { IoChevronForward, IoEllipsisHorizontal } from 'react-icons/io5'
import type { PlayScope } from '../ipc/player'
import { PlaylistChoices } from './AddToPlaylist'
import { IconButton } from './IconButton'
import { menuContent, menuItem } from './menuStyles'

export interface Action {
  label: string
  disabled?: boolean
  onSelect?: () => void
  /** Makes this a submenu of playlists that these tracks can be added to. */
  playlistScope?: PlayScope
}

/** A "more options" button and its menu. */
export function ActionMenu({
  label,
  actions,
  className,
}: {
  label: string
  actions: Action[]
  className?: string
}) {
  return (
    <Menu.Root modal={false}>
      <Menu.Trigger asChild>
        <IconButton label={label} icon={IoEllipsisHorizontal} className={className} />
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Content align="end" sideOffset={4} className={menuContent}>
          {actions.map((action) =>
            action.playlistScope ? (
              <Menu.Sub key={action.label}>
                <Menu.SubTrigger
                  disabled={action.disabled}
                  className={`${menuItem} flex items-center justify-between gap-4`}
                >
                  {action.label}
                  <IoChevronForward aria-hidden />
                </Menu.SubTrigger>
                <Menu.Portal>
                  <Menu.SubContent
                    sideOffset={4}
                    className={`${menuContent} max-h-80 overflow-y-auto`}
                  >
                    <PlaylistChoices scope={action.playlistScope} />
                  </Menu.SubContent>
                </Menu.Portal>
              </Menu.Sub>
            ) : (
              <Menu.Item
                key={action.label}
                disabled={action.disabled}
                onSelect={action.onSelect}
                className={menuItem}
              >
                {action.label}
              </Menu.Item>
            ),
          )}
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  )
}

import * as Menu from '@radix-ui/react-dropdown-menu'
import { IoEllipsisHorizontal } from 'react-icons/io5'
import { IconButton } from './IconButton'

export interface Action {
  label: string
  disabled?: boolean
  onSelect?: () => void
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
        <Menu.Content
          align="end"
          sideOffset={4}
          className="bg-elevated text-fg z-50 min-w-48 rounded-md p-1 text-sm shadow-lg"
        >
          {actions.map((action) => (
            <Menu.Item
              key={action.label}
              disabled={action.disabled}
              onSelect={action.onSelect}
              className="data-highlighted:bg-panel cursor-pointer rounded px-3 py-2 outline-none data-disabled:cursor-default data-disabled:opacity-40"
            >
              {action.label}
            </Menu.Item>
          ))}
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  )
}

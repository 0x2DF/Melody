import type { ComponentProps } from 'react'
import type { IconType } from 'react-icons'
import { cn } from './cn'

type Props = ComponentProps<'button'> & {
  label: string
  icon: IconType
  size?: number
  /** For a toggle: whether it is on. */
  pressed?: boolean
}

export function IconButton({ label, icon: Icon, size = 20, pressed, className, ...props }: Props) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      aria-pressed={pressed}
      className={cn(
        'text-muted hover:text-fg shrink-0 rounded-full p-2 disabled:cursor-not-allowed disabled:opacity-40',
        pressed && 'text-accent hover:text-accent',
        className,
      )}
      {...props}
    >
      <Icon size={size} aria-hidden />
    </button>
  )
}

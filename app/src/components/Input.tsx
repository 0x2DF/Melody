import type { ComponentProps } from 'react'
import { cn } from './cn'

export function Input({ className, ...props }: ComponentProps<'input'>) {
  return (
    <input
      className={cn(
        'w-full rounded-md border border-transparent bg-elevated px-3 py-2 text-sm text-fg placeholder:text-muted disabled:opacity-50',
        className,
      )}
      {...props}
    />
  )
}

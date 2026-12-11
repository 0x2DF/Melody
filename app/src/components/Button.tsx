import type { ComponentProps } from 'react'
import { cn } from './cn'

const variants = {
  primary: 'bg-accent text-on-accent hover:opacity-80',
  ghost: 'text-muted hover:text-fg',
}

type Props = ComponentProps<'button'> & { variant?: keyof typeof variants }

export function Button({ variant = 'primary', className, type = 'button', ...props }: Props) {
  return (
    <button
      type={type}
      className={cn(
        'rounded-full px-4 py-2 font-bold transition disabled:cursor-not-allowed disabled:opacity-50',
        variants[variant],
        className,
      )}
      {...props}
    />
  )
}

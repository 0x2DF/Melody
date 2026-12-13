import type { ComponentProps } from 'react'
import { cn } from './cn'

export function Box({ className, ...props }: ComponentProps<'div'>) {
  return <div className={cn('skin-panel rounded-panel bg-panel', className)} {...props} />
}

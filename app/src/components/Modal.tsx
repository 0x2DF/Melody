import * as Dialog from '@radix-ui/react-dialog'
import type { ReactNode } from 'react'
import { IoClose } from 'react-icons/io5'
import { cn } from './cn'

interface Props {
  open: boolean
  onOpenChange: (open: boolean) => void
  title: string
  description?: string
  /** Controls in the header, beside the close button. */
  actions?: ReactNode
  /** Sizes the dialog, in place of the usual width. */
  className?: string
  children: ReactNode
}

export function Modal({
  open,
  onOpenChange,
  title,
  description,
  actions,
  className,
  children,
}: Props) {
  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 bg-window/80" />
        <Dialog.Content
          className={cn(
            'skin-panel rounded-panel bg-panel fixed top-1/2 left-1/2 max-h-full w-full max-w-md -translate-x-1/2 -translate-y-1/2 overflow-y-auto p-6',
            className,
          )}
          {...(description ? {} : { 'aria-describedby': undefined })}
        >
          <div className={cn('mb-2 flex items-center gap-4', actions ? 'pr-9' : 'pr-6')}>
            <Dialog.Title className="min-w-0 flex-1 text-xl font-bold">{title}</Dialog.Title>
            {actions}
          </div>
          {description && (
            <Dialog.Description className="text-muted mb-4 text-sm">
              {description}
            </Dialog.Description>
          )}
          {children}
          <Dialog.Close
            aria-label="Close"
            className={cn(
              'text-muted hover:text-fg absolute right-3 rounded-pill p-1',
              // In line with the header's controls.
              actions ? 'top-6' : 'top-3',
            )}
          >
            <IoClose size={20} />
          </Dialog.Close>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

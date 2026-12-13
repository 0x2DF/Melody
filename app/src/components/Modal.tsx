import * as Dialog from '@radix-ui/react-dialog'
import type { ReactNode } from 'react'
import { IoClose } from 'react-icons/io5'

interface Props {
  open: boolean
  onOpenChange: (open: boolean) => void
  title: string
  description?: string
  children: ReactNode
}

export function Modal({ open, onOpenChange, title, description, children }: Props) {
  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 bg-window/80" />
        <Dialog.Content
          className="skin-panel rounded-panel bg-panel fixed top-1/2 left-1/2 w-full max-w-md -translate-x-1/2 -translate-y-1/2 p-6"
          {...(description ? {} : { 'aria-describedby': undefined })}
        >
          <Dialog.Title className="mb-2 text-xl font-bold">{title}</Dialog.Title>
          {description && (
            <Dialog.Description className="text-muted mb-4 text-sm">
              {description}
            </Dialog.Description>
          )}
          {children}
          <Dialog.Close
            aria-label="Close"
            className="text-muted hover:text-fg absolute top-3 right-3 rounded-pill p-1"
          >
            <IoClose size={20} />
          </Dialog.Close>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

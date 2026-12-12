import { Toaster } from 'react-hot-toast'

export function Toasts() {
  return (
    <Toaster
      position="bottom-center"
      toastOptions={{
        className: 'skin-panel',
        style: {
          background: 'var(--melody-elevated)',
          color: 'var(--melody-text)',
          borderRadius: 'var(--melody-radius-control)',
        },
      }}
    />
  )
}

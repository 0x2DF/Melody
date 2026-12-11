import { Toaster } from 'react-hot-toast'

export function Toasts() {
  return (
    <Toaster
      position="bottom-center"
      toastOptions={{
        style: { background: 'var(--melody-elevated)', color: 'var(--melody-text)' },
      }}
    />
  )
}

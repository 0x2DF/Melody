import { useQuery } from '@tanstack/react-query'
import { dataLocation, MOVE_FAILED } from '../ipc/data'
import { ViewState } from './ViewState'

export function DataSettings() {
  const location = useQuery({ queryKey: ['data-location'], queryFn: dataLocation })
  if (!location.data) return <ViewState error={location.error} onRetry={location.refetch} />
  const { path, notice } = location.data
  return (
    <>
      <p className="text-muted text-sm">
        Your library, playlists, history and logs. Melody keeps them in the folder it is installed
        in.
      </p>
      <p className="text-sm break-all">{path}</p>
      {notice && (
        <p role="alert" className="text-sm">
          {notice === 'notWritable'
            ? 'Melody cannot write to its install folder, so your data is here instead. Install Melody in a folder you can write to, and the data moves there.'
            : MOVE_FAILED.message}
        </p>
      )}
    </>
  )
}

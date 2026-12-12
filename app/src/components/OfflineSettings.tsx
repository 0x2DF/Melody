import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { plural } from '../format'
import { cacheClear, cacheSetLocation, type CacheStatus } from '../ipc/cache'
import type { Settings } from '../ipc/settings'
import { showError, showSuccess } from '../notify'
import { useSetSetting } from '../useSettings'
import { Button } from './Button'
import { ConfirmModal } from './ConfirmModal'
import { useCacheStatus } from './offline'
import { SettingSwitch } from './SettingSwitch'
import { ViewState } from './ViewState'

const GB = 1024 ** 3
const LIMITS = [1, 5, 10, 25, 50].map((size) => size * GB)

const size = (bytes: number) =>
  bytes >= GB ? `${Number((bytes / GB).toFixed(1))} GB` : `${Math.ceil(bytes / 1024 ** 2)} MB`

function Cache({ status, settings }: { status: CacheStatus; settings: Settings }) {
  const client = useQueryClient()
  const setLimit = useSetSetting('cache.limitBytes')
  const move = useMutation({
    mutationFn: cacheSetLocation,
    onSuccess: (next) => client.setQueryData(['cache'], next),
    onError: showError,
  })
  const [clearing, setClearing] = useState(false)
  const limit = settings['cache.limitBytes']

  return (
    <>
      <p className="text-muted text-sm">
        Music from your sources that is kept on this device. {size(status.usedBytes)} used.
      </p>
      {status.overLimit > 0 && (
        <p role="alert" className="text-sm">
          Not everything marked for offline use fits: {plural(status.overLimit, 'track')} left out.
          Raise the limit or unmark something.
        </p>
      )}
      <div className="flex items-center gap-3">
        <div className="min-w-0 flex-1">
          <p className="font-semibold">Location</p>
          <p className="text-muted truncate text-sm" title={status.location}>
            {status.location}
          </p>
        </div>
        {settings['cache.location'] !== '' && (
          <Button variant="ghost" disabled={move.isPending} onClick={() => move.mutate(true)}>
            Use default
          </Button>
        )}
        <Button disabled={move.isPending} onClick={() => move.mutate(false)}>
          {move.isPending ? 'Moving…' : 'Change'}
        </Button>
      </div>
      <label className="flex items-center gap-4">
        <span className="flex-1 font-semibold">Size limit</span>
        <select
          aria-label="Size limit"
          value={limit}
          onChange={(event) => setLimit.mutate(Number(event.target.value))}
          className="border-control bg-elevated rounded-md border px-3 py-2 text-sm"
        >
          {[...new Set([...LIMITS, ...(limit ? [limit] : [])])]
            .sort((a, b) => a - b)
            .map((bytes) => (
              <option key={bytes} value={bytes}>
                {size(bytes)}
              </option>
            ))}
          <option value={0}>No limit</option>
        </select>
      </label>
      <SettingSwitch
        setting="cache.whileStreaming"
        label="Keep what you play"
        hint="Keep a copy of each track that streams in full."
        value={settings['cache.whileStreaming']}
      />
      <Button className="self-start" onClick={() => setClearing(true)}>
        Clear offline cache
      </Button>
      <ConfirmModal
        open={clearing}
        onOpenChange={setClearing}
        title="Clear the offline cache?"
        description="Every cached copy is deleted and nothing stays marked for offline use. Your own files are not touched."
        confirmLabel="Clear"
        onConfirm={() =>
          void cacheClear()
            .then(() => showSuccess('The offline cache is empty.'))
            .catch(showError)
        }
      />
    </>
  )
}

export function OfflineSettings({ settings }: { settings: Settings }) {
  const status = useCacheStatus()
  return status.data ? (
    <Cache status={status.data} settings={settings} />
  ) : (
    <ViewState error={status.error} onRetry={status.refetch} />
  )
}

import { useState } from 'react'
import { plural } from '../format'
import type { Source, SourceStatus } from '../ipc/sources'
import { useAccess } from '../stores/session'
import { useUiStore } from '../stores/ui'
import { useRefreshSource, useRemoveSource, useSources } from '../useSources'
import { Button } from './Button'
import { ConfirmModal } from './ConfirmModal'
import { Modal } from './Modal'
import { SourceForm } from './SourceForm'
import { ViewState } from './ViewState'

const STATUS: Record<SourceStatus, string> = {
  online: 'Online',
  refreshing: 'Refreshing…',
  unreachable: 'Unreachable',
  auth_failed: 'Sign-in refused',
  invalid: 'Can’t be read',
}

function Row({
  source,
  onEdit,
  onRemove,
}: {
  source: Source
  onEdit: () => void
  onRemove: () => void
}) {
  const refresh = useRefreshSource()
  const busy = source.status === 'refreshing' || refresh.isPending
  return (
    <li className="bg-elevated flex flex-wrap items-center gap-x-4 rounded-md px-4 py-2">
      <div className="min-w-0 flex-1">
        <p className="flex items-center gap-2 text-sm">
          <span className="truncate font-semibold">{source.name}</span>
          <span className="bg-panel shrink-0 rounded-pill px-2 py-0.5 text-xs">
            {STATUS[source.status]}
          </span>
        </p>
        <p className="text-muted truncate text-xs" title={source.url}>
          {plural(source.trackCount, 'track')} · {source.url}
        </p>
        {source.message && <p className="text-muted text-xs">{source.message}</p>}
      </div>
      <Button
        variant="ghost"
        aria-label={`Refresh ${source.name}`}
        disabled={busy}
        onClick={() => refresh.mutate(source.id)}
      >
        Refresh
      </Button>
      <Button variant="ghost" aria-label={`Edit ${source.name}`} onClick={onEdit}>
        Edit
      </Button>
      <Button variant="ghost" aria-label={`Remove ${source.name}`} onClick={onRemove}>
        Remove
      </Button>
    </li>
  )
}

function Sources() {
  const sources = useSources()
  const remove = useRemoveSource()
  /** `null` adds a new one; `undefined` shows no form. */
  const [editing, setEditing] = useState<Source | null | undefined>(undefined)
  const [removing, setRemoving] = useState<Source | null>(null)
  if (!sources.data) return <ViewState error={sources.error} onRetry={sources.refetch} />
  const close = () => setEditing(undefined)

  return (
    <>
      <p className="text-muted text-sm">
        Music you host yourself. It plays straight from there to this device.
      </p>
      <ul aria-label="Sources" className="flex flex-col gap-1">
        {sources.data.map((source) => (
          <Row
            key={source.id}
            source={source}
            onEdit={() => setEditing(source)}
            onRemove={() => setRemoving(source)}
          />
        ))}
      </ul>
      <Button className="self-start" onClick={() => setEditing(null)}>
        Add source
      </Button>
      <Modal
        open={editing !== undefined}
        onOpenChange={(open) => !open && close()}
        title={editing ? 'Edit source' : 'Add source'}
      >
        <SourceForm source={editing ?? undefined} onDone={close} />
      </Modal>
      <ConfirmModal
        open={removing !== null}
        onOpenChange={(open) => !open && setRemoving(null)}
        title="Remove source?"
        description={`The tracks of “${removing?.name ?? ''}” and their offline copies will be removed from this device.`}
        confirmLabel="Remove source"
        onConfirm={() => removing && remove.mutate(removing.id)}
      />
    </>
  )
}

export function SourcesSettings() {
  const allowed = useAccess('catalog_sources')
  const signIn = useUiStore((state) => state.setSignInOpen)
  if (allowed === null) return null
  return allowed ? (
    <Sources />
  ) : (
    <>
      <p className="text-muted text-sm">
        Sign in to add your own catalog sources and stream from them.
      </p>
      <Button className="self-start" onClick={() => signIn(true)}>
        Sign in
      </Button>
    </>
  )
}

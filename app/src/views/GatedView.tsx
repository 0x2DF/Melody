import { GateSplash } from '../components/GateSplash'
import { Header } from '../components/Header'
import { ViewState } from '../components/ViewState'
import type { Feature } from '../ipc/auth'
import { useAccess } from '../stores/session'

/** A view behind a feature gate. The views themselves arrive in later phases. */
export function GatedView({ title, feature }: { title: string; feature: Feature }) {
  const allowed = useAccess(feature)
  return (
    <>
      <Header title={title} />
      {allowed === null ? (
        <ViewState error={null} onRetry={() => undefined} />
      ) : allowed ? (
        <p className="text-muted px-6">This view is not built yet.</p>
      ) : (
        <GateSplash feature={feature} />
      )}
    </>
  )
}

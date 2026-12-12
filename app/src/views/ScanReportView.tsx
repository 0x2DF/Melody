import { useQuery } from '@tanstack/react-query'
import { Header } from '../components/Header'
import { ViewState } from '../components/ViewState'
import { plural } from '../format'
import { scanReport } from '../ipc/library'

export function ScanReportView() {
  const report = useQuery({ queryKey: ['scan-report'], queryFn: scanReport })
  return (
    <>
      <Header title="Scan report">
        {report.data && <p>{plural(report.data.length, 'skipped file')} in the last scan</p>}
      </Header>
      {!report.data ? (
        <ViewState error={report.error} onRetry={report.refetch} />
      ) : report.data.length === 0 ? (
        <p className="text-muted px-6">Every file was read.</p>
      ) : (
        <ul className="flex flex-col gap-1 px-6 pb-4">
          {report.data.map((entry) => (
            <li key={entry.path} className="bg-elevated rounded-md px-4 py-2">
              <p className="text-sm break-all">{entry.path}</p>
              <p className="text-muted text-xs">{entry.reason}</p>
            </li>
          ))}
        </ul>
      )}
    </>
  )
}

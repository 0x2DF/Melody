import { Header } from '../components/Header'

export function ViewPlaceholder({ title }: { title: string }) {
  return (
    <>
      <Header title={title} />
      <p className="text-muted px-6">This view is not built yet.</p>
    </>
  )
}

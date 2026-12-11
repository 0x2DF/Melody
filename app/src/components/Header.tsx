import { RxCaretLeft, RxCaretRight } from 'react-icons/rx'
import { useNavigate } from 'react-router'

export function Header({ title }: { title: string }) {
  const navigate = useNavigate()
  const button = 'rounded-full bg-window/60 p-1 hover:opacity-80'
  return (
    <header className="from-header bg-linear-to-b to-transparent p-6">
      <div className="mb-4 flex gap-2">
        <button type="button" aria-label="Back" className={button} onClick={() => navigate(-1)}>
          <RxCaretLeft size={28} aria-hidden />
        </button>
        <button type="button" aria-label="Forward" className={button} onClick={() => navigate(1)}>
          <RxCaretRight size={28} aria-hidden />
        </button>
      </div>
      <h1 className="text-3xl font-bold">{title}</h1>
    </header>
  )
}

import type { CSSProperties, ReactNode } from 'react'
import { RxCaretLeft, RxCaretRight } from 'react-icons/rx'
import { useNavigate } from 'react-router'
import { HeaderAccount } from './Profile'

interface Props {
  title: string
  /** Gradient colour derived from artwork; the theme's by default. */
  color?: string
  /** Shown beside the title. */
  artwork?: ReactNode
  /** Shown under the title. */
  children?: ReactNode
}

export function Header({ title, color, artwork, children }: Props) {
  const navigate = useNavigate()
  const button = 'rounded-full bg-window/60 p-1 hover:opacity-80'
  return (
    <header
      className="from-header bg-linear-to-b to-transparent p-6"
      style={color ? ({ '--melody-header': color } as CSSProperties) : undefined}
    >
      <div className="mb-4 flex gap-2">
        <button type="button" aria-label="Back" className={button} onClick={() => navigate(-1)}>
          <RxCaretLeft size={28} aria-hidden />
        </button>
        <button type="button" aria-label="Forward" className={button} onClick={() => navigate(1)}>
          <RxCaretRight size={28} aria-hidden />
        </button>
        <div className="ml-auto">
          <HeaderAccount />
        </div>
      </div>
      <div className="flex items-end gap-6">
        {artwork}
        <div className="min-w-0 flex-1">
          <h1 className="text-3xl font-bold break-words">{title}</h1>
          {children && <div className="mt-2 text-sm">{children}</div>}
        </div>
      </div>
    </header>
  )
}

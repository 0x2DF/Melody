import * as RadixSlider from '@radix-ui/react-slider'
import { cn } from './cn'

interface Props {
  label: string
  value: number
  max?: number
  step?: number
  disabled?: boolean
  /** How the value is announced, when the number alone says little. */
  valueText?: string
  onChange: (value: number) => void
  /** When the pointer is released or a key has moved the thumb. */
  onCommit?: (value: number) => void
}

export function Slider({
  label,
  value,
  max = 1,
  step = 0.01,
  disabled,
  valueText,
  onChange,
  onCommit,
}: Props) {
  return (
    <RadixSlider.Root
      className={cn(
        'relative flex h-5 w-full touch-none items-center select-none',
        disabled && 'opacity-40',
      )}
      value={[value]}
      max={max}
      step={step}
      disabled={disabled}
      onValueChange={([next]) => onChange(next)}
      onValueCommit={([next]) => onCommit?.(next)}
    >
      <RadixSlider.Track className="bg-elevated relative h-1 grow rounded-full">
        <RadixSlider.Range className="bg-accent absolute h-full rounded-full" />
      </RadixSlider.Track>
      <RadixSlider.Thumb
        aria-label={label}
        aria-valuetext={valueText}
        className="bg-fg block size-3 rounded-full"
      />
    </RadixSlider.Root>
  )
}

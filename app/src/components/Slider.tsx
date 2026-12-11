import * as RadixSlider from '@radix-ui/react-slider'

interface Props {
  label: string
  value: number
  max?: number
  step?: number
  onChange: (value: number) => void
}

export function Slider({ label, value, max = 1, step = 0.01, onChange }: Props) {
  return (
    <RadixSlider.Root
      className="relative flex h-5 w-full touch-none items-center select-none"
      value={[value]}
      max={max}
      step={step}
      onValueChange={([next]) => onChange(next)}
    >
      <RadixSlider.Track className="bg-elevated relative h-1 grow rounded-full">
        <RadixSlider.Range className="bg-accent absolute h-full rounded-full" />
      </RadixSlider.Track>
      <RadixSlider.Thumb aria-label={label} className="bg-fg block size-3 rounded-full" />
    </RadixSlider.Root>
  )
}

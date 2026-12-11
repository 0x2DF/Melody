import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { Button } from '../components/Button'
import { Input } from '../components/Input'
import { Modal } from '../components/Modal'
import { Slider } from '../components/Slider'
import { toAppError } from '../ipc/errors'

describe('primitives', () => {
  it('Button does not submit forms by default', () => {
    render(<Button>Go</Button>)
    expect(screen.getByRole('button', { name: 'Go' })).toHaveAttribute('type', 'button')
  })

  it('Input accepts typing', async () => {
    render(<Input aria-label="Name" />)
    await userEvent.type(screen.getByRole('textbox', { name: 'Name' }), 'mix')
    expect(screen.getByRole('textbox')).toHaveValue('mix')
  })

  it('Modal is labelled and closes', async () => {
    const onOpenChange = vi.fn()
    render(
      <Modal open onOpenChange={onOpenChange} title="Create">
        body
      </Modal>,
    )
    expect(screen.getByRole('dialog', { name: 'Create' })).toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: 'Close' }))
    expect(onOpenChange).toHaveBeenCalledWith(false)
  })

  it('Slider is keyboard operable', async () => {
    const onChange = vi.fn()
    render(<Slider label="Volume" value={0.5} step={0.1} onChange={onChange} />)
    screen.getByRole('slider', { name: 'Volume' }).focus()
    await userEvent.keyboard('{ArrowRight}')
    expect(onChange).toHaveBeenCalledWith(0.6)
  })
})

describe('toAppError', () => {
  it('passes core errors through and wraps anything else', () => {
    const error = { code: 'DB_ERROR', message: 'm', retryable: true }
    expect(toAppError(error)).toBe(error)
    expect(toAppError('boom').code).toBe('UNKNOWN')
  })
})

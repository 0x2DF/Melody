import { transport } from './transport'

/** Levels in each column, from 0 Hz up to half the sample rate. */
export const BINS = 1025
/** The level `0` stands for; `255` is full scale. */
export const FLOOR_DB = -120

export interface Spectrogram {
  sampleRate: number
  channels: number
  durationMs: number
  columns: number
  /** Column after column, each of `BINS` levels from the lowest frequency up. */
  levels: Uint8Array
}

const HEADER = 12

export function parseSpectrogram(bytes: ArrayBuffer): Spectrogram {
  const header = new DataView(bytes, 0, HEADER)
  const levels = new Uint8Array(bytes, HEADER)
  return {
    sampleRate: header.getUint32(0, true),
    channels: header.getUint32(4, true),
    durationMs: header.getUint32(8, true),
    columns: levels.length / BINS,
    levels,
  }
}

/** Analyses a track's file. `request` names it, for cancelling. */
export const spectrogramGet = (id: string, request: number) =>
  transport().invoke<ArrayBuffer>('spectrogram_get', { id, request }).then(parseSpectrogram)
export const spectrogramCancel = (request: number) =>
  transport().invoke('spectrogram_cancel', { request })

/** `m:ss`, or `h:mm:ss` from an hour up. */
export function formatDuration(ms: number): string {
  const total = Math.round(ms / 1000)
  const hours = Math.floor(total / 3600)
  const minutes = Math.floor((total % 3600) / 60)
  const seconds = String(total % 60).padStart(2, '0')
  return hours > 0
    ? `${hours}:${String(minutes).padStart(2, '0')}:${seconds}`
    : `${minutes}:${seconds}`
}

const LOSSLESS = new Set(['FLAC', 'ALAC', 'WAV', 'AIFF', 'APE'])

/** `FLAC`, or `MP3 320`: a bitrate says little about lossless audio. */
export const formatQuality = ({ codec, bitrateKbps }: { codec?: string; bitrateKbps?: number }) =>
  !codec ? '' : LOSSLESS.has(codec) || !bitrateKbps ? codec : `${codec} ${bitrateKbps}`

export const plural = (count: number, noun: string, many = `${noun}s`) =>
  `${count.toLocaleString()} ${count === 1 ? noun : many}`

/** For narrowing lists in the UI: lowercase and without accents. */
export const fold = (text: string) => text.normalize('NFKD').replace(/[̀-ͯ]/g, '').toLowerCase()

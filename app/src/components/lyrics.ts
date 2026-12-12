import type { LyricLine } from '../ipc/playlists'

/** The index of the line being sung at `positionMs`: the last one that has
    started, or -1 before the first. The lines are in time order. */
export function currentLine(lines: LyricLine[], positionMs: number): number {
  let low = 0
  let high = lines.length
  while (low < high) {
    const middle = (low + high) >> 1
    if (lines[middle].timeMs <= positionMs) low = middle + 1
    else high = middle
  }
  return low - 1
}

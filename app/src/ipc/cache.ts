import type { CacheRef } from './generated/CacheRef'
import type { CacheStatus } from './generated/CacheStatus'
import { transport } from './transport'

export type { CacheRef, CacheStatus }

export const cacheStatus = () => transport().invoke<CacheStatus>('cache_status')
export const cachePin = (refs: CacheRef[]) => transport().invoke<void>('cache_pin', { refs })
export const cacheUnpin = (refs: CacheRef[]) => transport().invoke<void>('cache_unpin', { refs })
export const cacheClear = () => transport().invoke<void>('cache_clear')
/** Picks a folder for the cache, or goes back to the default one. */
export const cacheSetLocation = (reset: boolean) =>
  transport().invoke<CacheStatus>('cache_set_location', { reset })

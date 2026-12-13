import type { DataLocation } from './generated/DataLocation'
import { transport } from './transport'

export type { DataLocation }

export const MOVE_FAILED = {
  code: 'DATA_MOVE_FAILED',
  message:
    'Your data could not be moved beside Melody, so it is still where it was. Melody tries again next time.',
}

export const dataLocation = () => transport().invoke<DataLocation>('data_location_get')

import { createContext } from 'react'

/** The main view's scroll container, which virtualised lists measure against.
    It is state, so lists re-render once it exists. */
export const ScrollContext = createContext<HTMLDivElement | null>(null)

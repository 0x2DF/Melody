import { create } from 'zustand'
import type { RemoteResults } from '../ipc/explore'

/** Searches whose answers are kept, so going back to one shows them at once. */
const KEPT = 5

/** What sources answered, by query and then by source. */
interface SearchState {
  answers: Record<string, Record<string, RemoteResults>>
}

export const useSearchStore = create<SearchState>()(() => ({ answers: {} }))

export const addAnswer = (answer: RemoteResults) =>
  useSearchStore.setState(({ answers }) => {
    const rest = Object.entries(answers).filter(([query]) => query !== answer.query)
    const forQuery = { ...answers[answer.query], [answer.source.sourceId]: answer }
    return {
      answers: Object.fromEntries([...rest.slice(1 - KEPT), [answer.query, forQuery]]),
    }
  })

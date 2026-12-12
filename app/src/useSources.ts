import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { sourceRefresh, sourceRemove, sourcesList } from './ipc/sources'
import { showError } from './notify'

export function useSources() {
  return useQuery({ queryKey: ['sources'], queryFn: sourcesList })
}

export const useRefreshSource = () => useMutation({ mutationFn: sourceRefresh, onError: showError })

export function useRemoveSource() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: sourceRemove,
    onSuccess: () => client.invalidateQueries({ queryKey: ['sources'] }),
    onError: showError,
  })
}

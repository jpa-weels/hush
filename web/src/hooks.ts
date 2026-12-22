import { api, type Client, type ListRow } from './api'
import { useLoad } from './components/ui'

export function useListNames() {
  const { data } = useLoad(() => api<ListRow[]>('/lists'))
  const names: Record<number, string> = {}
  data?.forEach((l) => (names[l.id] = l.name))
  return names
}

export function useClients() {
  const { data } = useLoad(() => api<Client[]>('/clients'))
  return data ?? []
}

export const clientLabel = (ip: string, clients: Client[]) =>
  clients.find((c) => c.ip === ip)?.name ?? (ip.startsWith('mac:') ? 'Aparelho fora da rede' : ip)

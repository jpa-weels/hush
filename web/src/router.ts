// Minimal History API router.
import { useEffect, useState } from 'react'

export function navigate(path: string) {
  if (path === location.pathname + location.search) return
  history.pushState(null, '', path)
  window.dispatchEvent(new Event('addns:navigate'))
}

export function usePath() {
  const [path, setPath] = useState(location.pathname)
  useEffect(() => {
    const on = () => setPath(location.pathname)
    window.addEventListener('popstate', on)
    window.addEventListener('addns:navigate', on)
    return () => {
      window.removeEventListener('popstate', on)
      window.removeEventListener('addns:navigate', on)
    }
  }, [])
  return path
}

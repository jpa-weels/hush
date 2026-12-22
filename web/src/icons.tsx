// Inline SVG icons (stroke 1.6, 24 grid).
import type { ReactNode } from 'react'

const I = ({ children }: { children: ReactNode }) => (
  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    {children}
  </svg>
)

export const Icons = {
  dashboard: <I><rect x="3.5" y="3.5" width="7" height="9" rx="1.5" /><rect x="13.5" y="3.5" width="7" height="5" rx="1.5" /><rect x="13.5" y="11.5" width="7" height="9" rx="1.5" /><rect x="3.5" y="15.5" width="7" height="5" rx="1.5" /></I>,
  log: <I><path d="M5 6h14M5 12h14M5 18h9" /></I>,
  sites: <I><circle cx="12" cy="12" r="8.5" /><path d="M3.5 12h17M12 3.5c2.5 2.6 3.5 5.4 3.5 8.5s-1 5.9-3.5 8.5c-2.5-2.6-3.5-5.4-3.5-8.5s1-5.9 3.5-8.5Z" /></I>,
  lists: <I><path d="M8 6h12M8 12h12M8 18h12" /><circle cx="4" cy="6" r=".9" fill="currentColor" /><circle cx="4" cy="12" r=".9" fill="currentColor" /><circle cx="4" cy="18" r=".9" fill="currentColor" /></I>,
  rules: <I><circle cx="12" cy="12" r="8.5" /><path d="M6 18 18 6" /></I>,
  auto: <I><path d="M12 3.2c.5 0 .8.5 1 2 .6 4.3 1.4 5.1 5.7 5.7 1.4.2 1.9.5 1.9 1s-.5.8-1.9 1c-4.3.6-5.1 1.4-5.7 5.7-.2 1.4-.5 1.9-1 1.9s-.8-.5-1-1.9c-.6-4.3-1.4-5.1-5.7-5.7-1.4-.2-1.9-.5-1.9-1s.5-.8 1.9-1c4.3-.6 5.1-1.4 5.7-5.7.2-1.5.5-2 1-2Z" /></I>,
  upstream: <I><path d="M12 20V8M7 12l5-5 5 5" /><path d="M5 4h14" /></I>,
  clients: <I><rect x="6.5" y="3" width="11" height="18" rx="2.5" /><path d="M10.5 18h3" /></I>,
  settings: <I><path d="M4 7h10M18 7h2M4 17h4M12 17h8" /><circle cx="16" cy="7" r="2" /><circle cx="10" cy="17" r="2" /></I>,
  help: <I><circle cx="12" cy="12" r="8.5" /><path d="M9.6 9.4a2.5 2.5 0 1 1 3.4 2.3c-.6.3-1 .8-1 1.5v.6" /><circle cx="12" cy="16.8" r=".9" fill="currentColor" /></I>,
  logout: <I><path d="M14 4h4a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2h-4M10 16l-4-4 4-4M6 12h10" /></I>,
  menu: <I><path d="M4 7h16M4 12h16M4 17h16" /></I>,
  block: <I><circle cx="12" cy="12" r="8" /><path d="M6.5 17.5 17.5 6.5" /></I>,
  check: <I><path d="m5 12.5 4.5 4.5L19 7.5" /></I>,
  refresh: <I><path d="M19 12a7 7 0 1 1-2-4.9M19 4v4h-4" /></I>,
  trash: <I><path d="M5 7h14M10 7V5h4v2M7 7l1 13h8l1-13" /></I>,
  plus: <I><path d="M12 5v14M5 12h14" /></I>,
  sideCollapse: <I><rect x="3.5" y="4.5" width="17" height="15" rx="2.5" /><path d="M9.5 4.5v15M15.5 10l-2 2 2 2" /></I>,
  sideExpand: <I><rect x="3.5" y="4.5" width="17" height="15" rx="2.5" /><path d="M9.5 4.5v15M13.5 10l2 2-2 2" /></I>,
  eye: <I><path d="M2.5 12s3.5-6.5 9.5-6.5 9.5 6.5 9.5 6.5-3.5 6.5-9.5 6.5S2.5 12 2.5 12Z" /><circle cx="12" cy="12" r="2.8" /></I>,
  eyeOff: <I><path d="M2.5 12s3.5-6.5 9.5-6.5 9.5 6.5 9.5 6.5-3.5 6.5-9.5 6.5S2.5 12 2.5 12Z" /><circle cx="12" cy="12" r="2.8" /><path d="M4 4l16 16" /></I>,
  warn: <I><path d="M12 4 21 19.5H3L12 4Z" /><path d="M12 10v4" /><circle cx="12" cy="16.8" r=".8" fill="currentColor" /></I>,
  record: <I><circle cx="12" cy="12" r="7" fill="currentColor" stroke="none" /></I>,
  stop: <I><rect x="6" y="6" width="12" height="12" rx="2" fill="currentColor" stroke="none" /></I>,
  pause: <I><path d="M9 5v14M15 5v14" /></I>,
  play: <I><path d="M7 5l12 7-12 7z" fill="currentColor" stroke="none" /></I>,
  up: <I><path d="M12 19V5M6 11l6-6 6 6" /></I>,
  down: <I><path d="M12 5v14M6 13l6 6 6-6" /></I>,
  left: <I><path d="M15 6l-6 6 6 6" /></I>,
  right: <I><path d="M9 6l6 6-6 6" /></I>,
  search: <I><circle cx="11" cy="11" r="6.5" /><path d="m16 16 4 4" /></I>,
  clock: <I><circle cx="12" cy="12" r="9" /><path d="M12 7v5l3 2" /></I>,
  bolt: <I><path d="M13 3 5 13.5h6L10 21l8-10.5h-6L13 3Z" /></I>,
}

export const Logo = () => (
  <svg viewBox="0 0 48 48" aria-hidden="true">
    <path d="M24 5 39.5 10.5v11.2c0 10.4-6.6 17.4-15.5 21.3C15.1 39.1 8.5 32.1 8.5 21.7V10.5z" fill="#e76624" />
    <path d="M16.5 30.5 31.5 15.5" stroke="#000" strokeWidth="4.5" strokeLinecap="round" />
  </svg>
)

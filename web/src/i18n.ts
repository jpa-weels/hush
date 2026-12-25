// The install's language (Configurações > Geral). Every text is written in the
// three languages side by side: t('Salvar', 'Save', 'Guardar').
// The language is only known after /api/auth/status, so never call t() at the
// top level of a module: call it inside functions and components.

export type Lang = 'pt' | 'en' | 'es'

export const LANGS: Lang[] = ['pt', 'en', 'es']
export const LANG_NAMES: Record<Lang, string> = { pt: 'Português', en: 'English', es: 'Español' }

const LOCALES: Record<Lang, string> = { pt: 'pt-BR', en: 'en-US', es: 'es-ES' }
const HTML_LANG: Record<Lang, string> = { pt: 'pt-BR', en: 'en', es: 'es' }

let current: Lang = 'en'

export function t(pt: string, en: string, es: string): string {
  return current === 'pt' ? pt : current === 'es' ? es : en
}

export function getLang(): Lang {
  return current
}

export function setLang(l: Lang) {
  current = l
  document.documentElement.lang = HTML_LANG[l]
}

export function isLang(v: unknown): v is Lang {
  return v === 'pt' || v === 'en' || v === 'es'
}

/** The browser's language when it is one of ours, English otherwise. */
export function browserLang(): Lang {
  const n = (navigator.language || '').toLowerCase()
  return n.startsWith('pt') ? 'pt' : n.startsWith('es') ? 'es' : 'en'
}

/** Locale for dates and numbers: pt-BR, en-US or es-ES. */
export function locale(): string {
  return LOCALES[current]
}

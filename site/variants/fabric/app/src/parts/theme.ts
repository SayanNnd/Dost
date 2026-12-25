import { useEffect, useState } from 'react'
import type { Theme } from './cloth'

const KEY = 'dost-theme'

/** Day or night. index.html sets the first value before the page paints. The choice stays in this browser. */
export function useTheme() {
  const [theme, setTheme] = useState<Theme>(() => (document.documentElement.dataset.theme === 'dark' ? 'dark' : 'light'))
  useEffect(() => {
    document.documentElement.dataset.theme = theme
    try { localStorage.setItem(KEY, theme) } catch { /* A private window can refuse. The switch still works. */ }
  }, [theme])
  return [theme, setTheme] as const
}

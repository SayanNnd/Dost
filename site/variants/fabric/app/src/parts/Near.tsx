import { useEffect, useRef, useState, type ReactNode } from 'react'

/**
 * Shows its children only while they are near the screen. The cloth pieces of the kit each hold a WebGL context,
 * and a browser gives a page only a few, so a piece that is far away gives its context back.
 */
export function Near({ children, className, margin = 700 }: { children: ReactNode; className?: string; margin?: number }) {
  const box = useRef<HTMLDivElement>(null)
  const [near, setNear] = useState(false)
  useEffect(() => {
    const watch = new IntersectionObserver(([entry]) => setNear(entry.isIntersecting), { rootMargin: `${margin}px 0px` })
    watch.observe(box.current!)
    return () => watch.disconnect()
  }, [margin])
  return <div ref={box} className={className}>{near ? children : null}</div>
}

/** True while the screen matches a media query. */
export function useMedia(query: string) {
  const [matches, setMatches] = useState(() => matchMedia(query).matches)
  useEffect(() => {
    const media = matchMedia(query)
    const change = () => setMatches(media.matches)
    media.addEventListener('change', change)
    return () => media.removeEventListener('change', change)
  }, [query])
  return matches
}

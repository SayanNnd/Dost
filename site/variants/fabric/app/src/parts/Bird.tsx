import { useEffect, useRef } from 'react'
import { bird } from '../../../../_shared/bird.js'

export type BirdState = 'idle' | 'speaking' | 'thinking' | 'asking' | 'paused'

type Props = {
  id: string
  state?: BirdState
  /** The microphone is open: the crest stands up and moves with the voice. */
  listening?: boolean
  branch?: boolean
  /** Its name for a screen reader. Without it the bird is decoration. */
  label?: string
  className?: string
}

/** The pixel bird of the app, drawn by the shared painter. */
export function Bird({ id, state = 'idle', listening = false, branch = true, label, className }: Props) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const pen = useRef<ReturnType<typeof bird> | null>(null)

  // shortcut: bird() has no stop, so each bird that was on the page keeps one small timer. Add a stop in _shared when a page mounts many.
  useEffect(() => {
    pen.current = bird(canvas.current!, { id, branch })
  }, [branch])
  useEffect(() => { pen.current?.wear({ id }) }, [id])
  useEffect(() => { pen.current?.state(state) }, [state])
  useEffect(() => {
    pen.current?.open(listening)
    if (!listening || matchMedia('(prefers-reduced-motion: reduce)').matches) return
    const timer = setInterval(() => pen.current?.level(Math.random()), 150)
    return () => clearInterval(timer)
  }, [listening])

  return <canvas ref={canvas} className={['bird', className].filter(Boolean).join(' ')} role={label ? 'img' : undefined} aria-label={label} aria-hidden={label ? undefined : true} />
}

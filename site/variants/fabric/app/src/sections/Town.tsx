import { useEffect, useRef, useState } from 'react'
import { Button } from '@/components/fabricui/button'
import { FoldMap, type FoldMapHandle, type MapPlace } from '@/components/fabricui/map'
import { TOWN } from '../data'
import type { Theme } from '../parts/cloth'
import { Near, useMedia } from '../parts/Near'

const TRAIL = TOWN.map((place) => place.id)

export function Town({ bird, theme }: { bird: string; theme: Theme }) {
  const tall = useMedia('(max-width: 720px)')
  const [open, setOpen] = useState(false)
  const [at, setAt] = useState(TOWN[0].id)
  const map = useRef<FoldMapHandle>(null)
  const table = useRef<HTMLDivElement>(null)
  const seen = useRef(false)
  const place = TOWN.find((item) => item.id === at) ?? TOWN[0]

  const places: MapPlace[] = TOWN.map((item) => {
    const [x, y, side] = tall ? item.tall : item.wide
    return { id: item.id, name: item.name, kind: item.errand, note: item.say.text, lang: item.say.lang, x, y, side }
  })

  // The map unfolds by itself the first time it comes into view, and the pin walks to the first errand.
  useEffect(() => {
    const watch = new IntersectionObserver(([entry]) => {
      if (!entry.isIntersecting || seen.current) return
      seen.current = true
      setTimeout(() => map.current?.go(TOWN[1].id), 500)
    }, { threshold: 0.6 })
    watch.observe(table.current!)
    return () => watch.disconnect()
  }, [])

  return (
    <section className="town wrap" id="town" aria-labelledby="town-title">
      <div className="town__words">
        <p className="said">Everyone has a 5-minute task they've been avoiding for 5 days.</p>
        <h2 className="title" id="town-title">The walk you never take</h2>
        <p className="lead">
          This is a town of small errands. Drag the pin to a place and its card shows what you say to Dost in place of the walk.
        </p>
        <ul className="stops" aria-label="The places of the town">
          {TOWN.map((item) => (
            <li key={item.id}>
              <Button variant="soft" size="sm" className="stop" aria-pressed={item.id === at} onClick={() => map.current?.go(item.id)}>
                {item.name}
              </Button>
            </li>
          ))}
        </ul>
        <div className="say" aria-live="polite">
          <p className="hint">{place.id === 'home' ? 'At home you say' : `${place.errand}. You stay at home and say`}</p>
          <p className="say__line" lang={place.say.lang}>{place.say.text}</p>
        </div>
      </div>

      <div className="town__table" ref={table}>
        <Near className="town__sheet">
          <FoldMap
            // A new theme or bird makes a new sheet: the back of the cloth is a picture in the colours of the moment.
            key={`${theme} ${bird} ${tall}`}
            ref={map}
            title="Errand town"
            places={places}
            trail={TRAIL}
            width={tall ? 320 : 600}
            height={tall ? 500 : 400}
            onOpenChange={setOpen}
            onPlaceChange={setAt}
          />
        </Near>
        <div className="town__foot">
          <p className="hint">Drag the pin, or move it with the arrow keys. The cloth follows your hand too. The town is made up. The sentences are real.</p>
          <Button variant="ghost" className="key small" onClick={() => (open ? map.current?.close() : map.current?.open())}>
            {open ? 'Fold the map' : 'Unfold the map'}
          </Button>
        </div>
      </div>
    </section>
  )
}

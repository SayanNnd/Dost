// What the page takes from the chosen bird: the dye of the cloth, and words that read on its colour.
import { BIRDS } from '../../../../_shared/birds.js'
import { INK, mix, wordsOn } from './colour.js'

export type Theme = 'light' | 'dark'
type Look = { name: string; about: string; colors: { head: string; wing: string; chest: string; beak: string } }

const WHITE = '#ffffff'
const NIGHT = '#171a35'

/** The birds come from the shared list, so a new bird there shows here after a build. */
export const BIRD_IDS = Object.keys(BIRDS)
export const look = (id: string) => (BIRDS as Record<string, Look>)[id] ?? BIRDS.neeli

/** The cloth of a bird: the ground is the deep dye, and the folds that move over it are lighter. Deeper at night. */
export function dye(id: string, theme: Theme) {
  const { head } = look(id).colors
  return theme === 'light'
    ? { ground: mix(head, INK, 0.3), colors: [mix(head, INK, 0.12), mix(head, WHITE, 0.14), mix(head, WHITE, 0.5)] }
    : { ground: mix(head, NIGHT, 0.72), colors: [mix(head, NIGHT, 0.5), mix(head, NIGHT, 0.18), mix(head, WHITE, 0.3)] }
}

/** One rule for each bird and theme. A rule and not an inline style, because the cloth pictures of the kit copy rules only. */
export const birdCss = BIRD_IDS.map((id) => {
  const { head } = look(id).colors
  const cloth = (theme: Theme) => {
    const { ground } = dye(id, theme)
    return `--cloth: ${ground}; --cloth-deep: ${mix(ground, INK, 0.3)}; --cloth-lift: ${mix(ground, WHITE, 0.1)}; --grad-ground: ${ground};`
  }
  return [
    `.page[data-bird="${id}"] { --accent: ${head}; --on-accent: ${wordsOn(head)}; ${cloth('dark')} }`,
    `[data-theme="light"] .page[data-bird="${id}"] { ${cloth('light')} }`,
  ].join('\n')
}).join('\n')

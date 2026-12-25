// Gets each font from Google Fonts, cut down to the letters that the page shows, and writes src/fonts/.
// Run it again when Indian-language text changes:  node scripts/fonts.mjs
// Why so small: the cloth of Fabric Kit copies every font of the page into each picture that it makes.
import { execFileSync } from 'node:child_process'
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const app = fileURLToPath(new URL('..', import.meta.url))
const out = join(app, 'src/fonts')
// Google sends woff2 and variable fonts only to a browser that it knows.
const AGENT = 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36'

// One font for each script, in one weight: an Indian script needs many joined letters, and each weight brings them again.
// `blocks` are the first and the last code point that the font draws.
const SCRIPTS = [
  { family: 'Anek Devanagari', blocks: [[0x900, 0x97f]] },
  // The brand line and the name, heavy, for the title. shortcut: the letters are typed here again, change them with data.ts.
  { family: 'Anek Devanagari', as: 'Anek Devanagari Display', axes: 'wght@800', weight: '800', text: 'बोल दो.दोस्त' },
  { family: 'Anek Bangla', blocks: [[0x980, 0x9ff]] },
  { family: 'Anek Gurmukhi', blocks: [[0xa00, 0xa7f]] },
  { family: 'Anek Gujarati', blocks: [[0xa80, 0xaff]] },
  { family: 'Anek Odia', blocks: [[0xb00, 0xb7f]] },
  { family: 'Anek Tamil', blocks: [[0xb80, 0xbff]] },
  { family: 'Anek Telugu', blocks: [[0xc00, 0xc7f]] },
  { family: 'Anek Kannada', blocks: [[0xc80, 0xcff]] },
  { family: 'Anek Malayalam', blocks: [[0xd00, 0xd7f]] },
  { family: 'Noto Naskh Arabic', blocks: [[0x600, 0x6ff], [0x750, 0x77f]] },
  { family: 'Noto Sans Ol Chiki', blocks: [[0x1c50, 0x1c7f]] },
  { family: 'Noto Sans Meetei Mayek', blocks: [[0xabc0, 0xabff], [0xaae0, 0xaaff]] },
]

/** Every file with words of the page: our own source, and the shared languages. The copied kit has none. */
function sources(dir = join(app, 'src')) {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name)
    if (entry.isDirectory()) return ['fabricui', 'fonts'].includes(entry.name) ? [] : sources(path)
    return /\.(ts|tsx|js)$/.test(entry.name) ? [path] : []
  })
}

const text = [...sources(), join(app, '../../_shared/languages.js')].map((path) => readFileSync(path, 'utf8')).join('')
const letters = [...new Set(text)].sort()
const inside = (blocks) => letters.filter((letter) => blocks.some(([from, to]) => letter.codePointAt(0) >= from && letter.codePointAt(0) <= to))
const hex = (n) => n.toString(16).toUpperCase().padStart(4, '0')

async function get(url) {
  const answer = await fetch(url, { headers: { 'User-Agent': AGENT } })
  if (!answer.ok) throw new Error(`${answer.status} for ${url}`)
  return answer
}

/** The code points that a font file draws, read by fontconfig. Null when fontconfig is not installed. */
function drawn(file) {
  try {
    const ranges = execFileSync('fc-query', ['-f', '%{charset}', file], { encoding: 'utf8' }).trim().split(/\s+/)
    return ranges.map((range) => range.split('-').map((n) => parseInt(n, 16))).map(([from, to = from]) => [from, to])
  } catch {
    return null
  }
}

mkdirSync(out, { recursive: true })
const rules = ['/* Made by scripts/fonts.mjs. Do not edit by hand. */']
let missing = 0

for (const { family, as = family, axes = 'wght@500', weight = '400 700', blocks, text: own } of SCRIPTS) {
  const wanted = own ? [...new Set(own)] : inside(blocks)
  if (!wanted.length) continue
  const name = as.toLowerCase().replaceAll(' ', '-')
  const query = `family=${family.replaceAll(' ', '+')}:${axes}&text=${encodeURIComponent(wanted.join(''))}`
  const css = await (await get(`https://fonts.googleapis.com/css2?${query}`)).text()
  const url = css.match(/url\((https:[^)]+)\)/)?.[1]
  if (!url) throw new Error(`No font file for ${family}`)
  const file = join(out, `${name}.woff2`)
  writeFileSync(file, Buffer.from(await (await get(url)).arrayBuffer()))
  // One file serves every weight of the text, so the browser does not make a false bold.
  const range = blocks ? ` unicode-range: ${blocks.map(([from, to]) => `U+${hex(from)}-${hex(to)}`).join(', ')};` : ''
  rules.push(`@font-face { font-family: "${as}"; src: url("./${name}.woff2") format("woff2"); font-weight: ${weight}; font-display: swap;${range} }`)

  // The check: every letter that the page shows must be in the file. A letter that is not there shows as an empty box.
  const has = drawn(file)
  const gone = has ? wanted.filter((letter) => !has.some(([from, to]) => letter.codePointAt(0) >= from && letter.codePointAt(0) <= to)) : []
  missing += gone.length
  console.log(`${as}: ${wanted.length} letters${has ? '' : ' (not checked: no fc-query)'}${gone.length ? `, MISSING ${gone.map((l) => `U+${hex(l.codePointAt(0))}`).join(' ')}` : ''}`)
}

// Geist comes whole, but only its Latin part.
const geist = await (await get('https://fonts.googleapis.com/css2?family=Geist:wght@100..900')).text()
const latin = geist.split('/* latin */')[1]
const range = latin?.match(/unicode-range: ([^;]+);/)?.[1]
const url = latin?.match(/url\((https:[^)]+)\)/)?.[1]
if (!url || !range) throw new Error('No Latin part for Geist')
writeFileSync(join(out, 'geist.woff2'), Buffer.from(await (await get(url)).arrayBuffer()))
rules.push(`@font-face { font-family: "Geist"; src: url("./geist.woff2") format("woff2"); font-weight: 100 900; font-display: swap; unicode-range: ${range}; }`)
// The title face is the one of the app.
rules.push('@font-face { font-family: "Jersey 10"; src: url("../../../../_shared/fonts/jersey-10.woff2") format("woff2"); font-display: swap; }')

writeFileSync(join(out, 'fonts.css'), rules.join('\n') + '\n')
console.log(`Wrote ${rules.length - 1} fonts to src/fonts.`)
if (missing) process.exit(1)

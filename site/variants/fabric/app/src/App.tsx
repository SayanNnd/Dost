import { useState } from 'react'
import { PullCord } from '@/components/fabricui/pull-cord'
import { REPO } from './data'
import { birdCss } from './parts/cloth'
import { useTheme } from './parts/theme'
import { Hero } from './sections/Hero'
import { Town } from './sections/Town'

export function App() {
  const [theme, setTheme] = useTheme()
  const [bird] = useState('neeli')

  return (
    <div className="dost page" data-bird={bird}>
      <style>{birdCss}</style>
      <header className="top wrap">
        <a className="top__name" href="#main">Dost <small lang="hi">दोस्त</small></a>
        <a className="top__link top__link--far" href={REPO}>GitHub</a>
        <a className="top__link" href="#get">Get Dost</a>
        <PullCord className="top__cord" length={96} label="Night colours" checked={theme === 'dark'} onCheckedChange={(night) => setTheme(night ? 'dark' : 'light')} />
      </header>
      <main id="main">
        <Hero bird={bird} theme={theme} />
        <Town bird={bird} theme={theme} />
      </main>
    </div>
  )
}

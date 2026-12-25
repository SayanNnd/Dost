import { useEffect, useRef, useState } from 'react'
import { Button } from '@/components/fabricui/button'
import { Gradient } from '@/components/fabricui/gradient'
import { Moon } from '@/components/fabricui/moon'
import { Ripple } from '@/components/fabricui/ripple'
import { Toaster, toast, type AgentToast } from '@/components/fabricui/toast'
import { MAIL, PLATFORMS } from '../data'
import { Bird, type BirdState } from '../parts/Bird'
import { dye, look, type Theme } from '../parts/cloth'

// What the stage shows. The words are the ones of the app: Dost listens, thinks, works, asks, and then it is done.
type Step = 'idle' | 'listening' | 'thinking' | 'working' | 'asking' | 'sending' | 'done'

const WORDS = MAIL.say.text.split(' ')
const ORB = { idle: 'idle', listening: 'listening', thinking: 'thinking', working: 'thinking', asking: 'speaking', sending: 'speaking', done: 'done' } as const
const BIRD: Record<Step, BirdState> = { idle: 'idle', listening: 'idle', thinking: 'thinking', working: 'thinking', asking: 'asking', sending: 'speaking', done: 'idle' }
const SAYS: Record<Step, string> = { idle: 'Dost is ready', listening: 'Dost listens', thinking: 'Dost thinks', working: 'Dost works', asking: 'Dost asks', sending: 'Dost speaks', done: 'Dost is done' }
const EMPTY = { open: false, to: '', body: '', sent: false }

const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches

export function Hero({ bird, theme }: { bird: string; theme: Theme }) {
  const [step, setStep] = useState<Step>('idle')
  const [heard, setHeard] = useState(0)
  const [mail, setMail] = useState(EMPTY)
  // The step for code that runs later than the picture: a timer, or a button of the toast.
  const at = useRef<Step>('idle')
  // Each play has a number. A step that wakes up after a stop or a new play sees another number and ends.
  const play = useRef(0)
  const card = useRef<AgentToast | undefined>(undefined)
  const held = useRef(false)
  const cloth = dye(bird, theme)
  const Orb = theme === 'light' ? Ripple : Moon

  // While the key is down the words come at the speed of speech.
  useEffect(() => {
    if (step !== 'listening' || heard >= WORDS.length) return
    const timer = setTimeout(() => setHeard((n) => n + 1), 240)
    return () => clearTimeout(timer)
  }, [step, heard])
  useEffect(() => () => { play.current++ }, [])

  function go(next: Step) {
    at.current = next
    setStep(next)
  }

  /** Back to the start: the mail is empty and no step of the last play can come back. */
  function clear() {
    play.current++
    card.current?.dismiss()
    card.current = undefined
    setMail(EMPTY)
    setHeard(0)
  }

  /** Dost does the mail. Every wait can be the last one, when the visitor stops the play. */
  async function work() {
    const mine = ++play.current
    const wait = (ms: number) => new Promise<boolean>((done) => setTimeout(() => done(mine === play.current), still() ? ms / 3 : ms))
    const type = async (key: 'to' | 'body', text: string) => {
      // Whole letters with their marks: a Hindi letter is not cut in two.
      const letters = still() ? [text] : [...new Intl.Segmenter('hi', { granularity: 'grapheme' }).segment(text)].map((part) => part.segment)
      let now = ''
      for (const letter of letters) {
        now += letter
        setMail((m) => ({ ...m, [key]: now }))
        if (!(await wait(55))) return false
      }
      return true
    }

    setHeard(WORDS.length)
    go('thinking')
    if (!(await wait(900))) return
    go('working')
    setMail({ ...EMPTY, open: true })
    card.current = toast.agent({ title: 'Clicked "Compose"', description: 'A new mail opens.', progress: 0.2 })
    if (!(await wait(1300))) return
    card.current?.step({ title: 'Typing the address', description: MAIL.to, progress: 0.45 })
    if (!(await wait(250)) || !(await type('to', MAIL.to)) || !(await wait(500))) return
    card.current?.step({ title: 'Typing the message', description: MAIL.body.text, descriptionLang: MAIL.body.lang, progress: 0.75 })
    if (!(await wait(250)) || !(await type('body', MAIL.body.text)) || !(await wait(700))) return
    go('asking')
    card.current?.step({
      title: MAIL.ask.text, titleLang: MAIL.ask.lang, description: 'Dost waits for your yes.', state: 'waiting',
      actions: [{ label: MAIL.yes.text, lang: MAIL.yes.lang, look: 'primary', onClick: yes }, { label: 'No', look: 'ghost', onClick: no }],
    })
  }

  function yes() {
    const mine = ++play.current
    go('sending')
    setMail((m) => ({ ...m, sent: true }))
    card.current?.step({ title: MAIL.done.text, titleLang: MAIL.done.lang, description: 'Sent after your yes.', state: 'done' })
    setTimeout(() => { if (mine === play.current) go('done') }, 1800)
  }

  function no() {
    clear()
    go('idle')
    toast.info('Not sent.', { description: 'You said no, so Dost stops here.' })
  }

  function press() {
    if (held.current) return
    const now = at.current
    if (now === 'thinking' || now === 'working' || now === 'sending') {
      // The app does the same: talk, and Dost goes quiet.
      clear()
      go('idle')
      toast.info('Stopped.', { description: 'Dost stops when you talk.' })
      return
    }
    held.current = true
    if (now === 'asking') return
    clear()
    go('listening')
  }

  function release() {
    if (!held.current) return
    held.current = false
    if (at.current === 'asking') yes()
    else if (at.current === 'listening') work()
  }

  const label = step === 'listening' ? 'Listening' : step === 'asking' ? <>Say <span lang={MAIL.yes.lang}>{MAIL.yes.text}</span></> : step === 'thinking' || step === 'working' || step === 'sending' ? 'Talk to stop Dost' : 'Hold to talk'
  const ready = PLATFORMS.filter((platform) => platform.status === 'ready' && platform.link)

  return (
    <section className="hero wrap" aria-labelledby="hero-title">
      <h1 className="title" id="hero-title">
        <span lang="hi">बोल दो.</span> <span lang="hi-Latn">Ho jayega.</span>
      </h1>
      <div className="hero__say">
        <p className="lead">Say it in your language. Dost does it on your computer.</p>
        <div className="hero__go">
          {ready.map((platform, i) => (
            <a key={platform.id} className={`fui-btn key ${i ? '' : 'go'}`} href={platform.link!}>{platform.label}</a>
          ))}
        </div>
      </div>

      <div className="stage" data-step={step}>
        {/* The kit draws light on dark cloth only in its dark theme, so the cloth keeps that theme by day too. */}
        <div className="stage__cloth" data-theme="dark">
          <Gradient variant="weave" colors={cloth.colors} dither={0.35} speed={0.5} aria-hidden="true" />
        </div>
        <div className="stage__wave" aria-hidden="true" />

        <div className="you">
          <p className="heard box" lang={MAIL.say.lang}>
            {WORDS.map((word, i) => <span key={i} data-on={i < heard || undefined}>{word} </span>)}
          </p>
          <Button
            className="key go talk"
            aria-describedby="talk-hint"
            onPointerDown={(event) => { if (event.button === 0) { event.currentTarget.setPointerCapture(event.pointerId); press() } }}
            onPointerUp={release}
            onPointerCancel={release}
            onKeyDown={(event) => { if (event.key === ' ' || event.key === 'Enter') { event.preventDefault(); if (!event.repeat) press() } }}
            onKeyUp={(event) => { if (event.key === ' ' || event.key === 'Enter') { event.preventDefault(); release() } }}
            onBlur={release}
            // A screen reader clicks without a key or a pointer: one click is a short talk.
            onClick={(event) => { if (event.detail === 0 && !held.current) { press(); release() } }}
          >
            {label}
          </Button>
        </div>

        <div className="perch">
          <Orb className="orb" state={ORB[step]} size={264} label={SAYS[step]} />
          <Bird id={bird} state={BIRD[step]} listening={step === 'listening'} label={`${look(bird).name}, the bird of Dost`} />
        </div>

        <div className="screen">
          <div className="mail box" data-open={mail.open || undefined} aria-hidden="true">
            <p className="mail__bar"><span>Mail</span><span className="mail__new" data-on={mail.open || undefined}>Compose</span></p>
            <p className="mail__row"><span>To</span><b>{mail.to}</b></p>
            <p className="mail__text" lang={MAIL.body.lang}>{mail.body}</p>
            <p className="mail__send" data-on={step === 'asking' || undefined} data-sent={mail.sent || undefined}>{mail.sent ? 'Sent' : 'Send'}</p>
          </div>
          <div className="steps"><Toaster max={1} duration={3200} /></div>
        </div>
      </div>

      <div className="hero__notes">
        <p className="hint" id="talk-hint">
          Hold the button, or hold Space on it. This page does not use your microphone: it plays the example of the team. In the app the key is <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>Space</kbd>.
        </p>
        <p className="hint">Dost is a voice agent built on Sarvam AI. It is free and open source, MIT. You need your own Sarvam API key.</p>
      </div>
    </section>
  )
}

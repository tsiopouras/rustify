import { useEffect, useRef, useState } from 'react'
import { animate, motion, useInView, useScroll, useTransform } from 'framer-motion'
import Logo from './Logo'
import FeatureTour from './FeatureTour'
import { DownloadCards } from './DownloadButtons'
import { Aurora } from './Hero'
import { BLUE_DEEP, BLUE_LIGHT, BODY, CPU_LESS, DISPLAY, EXE_SIZE, GITHUB_URL, MEMORY_TIMES, VERSION } from '../brand'

const serif = DISPLAY
const sans = BODY
const ease = [0.22, 1, 0.36, 1] as const

const eyebrow: React.CSSProperties = {
  fontFamily: sans, fontSize: '11px', fontWeight: 600, letterSpacing: '0.3em', textTransform: 'uppercase', color: BLUE_LIGHT,
}

function Reveal({ children, delay = 0, y = 40, style, className }: { children: React.ReactNode; delay?: number; y?: number; style?: React.CSSProperties; className?: string }) {
  return (
    <motion.div
      className={className}
      initial={{ opacity: 0, y }}
      whileInView={{ opacity: 1, y: 0 }}
      viewport={{ once: true, amount: 0.25 }}
      transition={{ duration: 0.9, delay, ease }}
      style={style}
    >
      {children}
    </motion.div>
  )
}

function Head({ kicker, light, bold, sub }: { kicker: string; light: string; bold: string; sub?: string }) {
  return (
    <Reveal style={{ textAlign: 'center', maxWidth: '760px', margin: '0 auto' }}>
      <div style={eyebrow}>{kicker}</div>
      <h2 style={{ fontFamily: serif, margin: '18px 0 0', lineHeight: 0.98, letterSpacing: '-0.04em' }}>
        <span style={{ display: 'block', fontWeight: 300, fontSize: 'clamp(2.4rem, 6vw, 4.6rem)' }}>{light}</span>
        <span style={{ display: 'block', fontWeight: 800, fontSize: 'clamp(2.4rem, 6vw, 4.6rem)' }}>{bold}</span>
      </h2>
      {sub && <p style={{ fontFamily: sans, fontSize: '17px', lineHeight: 1.55, color: 'rgba(255,255,255,0.72)', margin: '22px auto 0', maxWidth: '560px' }}>{sub}</p>}
    </Reveal>
  )
}

/* ---------- The app, tilting up into view ---------- */
function Showcase() {
  const ref = useRef<HTMLDivElement>(null)
  const { scrollYProgress } = useScroll({ target: ref, offset: ['start end', 'center center'] })
  const rotateX = useTransform(scrollYProgress, [0, 1], [26, 0])
  const scale = useTransform(scrollYProgress, [0, 1], [0.84, 1])
  const glow = useTransform(scrollYProgress, [0, 1], [0, 1])
  return (
    <section style={{ position: 'relative', overflow: 'hidden', padding: 'clamp(96px, 14vw, 140px) 20px clamp(48px, 8vw, 80px)', background: 'linear-gradient(to bottom, #000 0%, #04070f 100%)' }}>
      <Head kicker="The player" light="Not a browser." bold="A real app." sub="Your playlists, Liked Songs, albums, artists and podcasts, exactly as they are on Spotify. Drawn natively by Rust, not by a hidden copy of Chrome." />
      <div ref={ref} style={{ perspective: '1600px', maxWidth: '1120px', margin: '70px auto 0' }}>
        <motion.div style={{ rotateX, scale, transformOrigin: '50% 100%', position: 'relative' }}>
          <motion.div style={{ opacity: glow, position: 'absolute', inset: '-8% -6%', background: `radial-gradient(ellipse at 50% 60%, rgba(30,107,229,0.45) 0%, transparent 62%)`, filter: 'blur(40px)', zIndex: 0 }} />
          <img src="/shots/home.png" alt="Rustify's Home page with playlists, the now-playing card and live lyrics" width={1400} height={860} loading="lazy"
            style={{ position: 'relative', zIndex: 1, width: '100%', height: 'auto', borderRadius: '16px', border: '1px solid rgba(255,255,255,0.1)', boxShadow: '0 40px 120px rgba(0,0,0,0.7)' }} />
        </motion.div>
      </div>
    </section>
  )
}

/* ---------- Performance ---------- */
function Counter({ to, suffix }: { to: number; suffix: string }) {
  const ref = useRef<HTMLSpanElement>(null)
  const inView = useInView(ref, { once: true, amount: 0.6 })
  const [n, setN] = useState(0)
  useEffect(() => {
    if (!inView) return
    const c = animate(0, to, { duration: 1.8, ease: [0.16, 1, 0.3, 1], onUpdate: (v) => setN(Math.round(v)) })
    return () => c.stop()
  }, [inView, to])
  return <span ref={ref}>{n}{suffix}</span>
}

function Bar({ name, share, highlight, delay }: { name: string; share: number; highlight?: boolean; delay: number }) {
  return (
    <div style={{ display: 'grid', gridTemplateColumns: '92px 1fr', alignItems: 'center', gap: '14px' }}>
      <span style={{ fontFamily: sans, fontSize: '12px', color: highlight ? '#fff' : 'rgba(255,255,255,0.55)', fontWeight: highlight ? 600 : 500 }}>{name}</span>
      <div style={{ height: '10px', borderRadius: '999px', background: 'rgba(255,255,255,0.06)', overflow: 'hidden' }}>
        <motion.div
          initial={{ width: 0 }} whileInView={{ width: `${share}%` }} viewport={{ once: true, amount: 0.8 }}
          transition={{ duration: 1.4, delay, ease }}
          style={{ height: '100%', borderRadius: '999px', background: highlight ? `linear-gradient(90deg, ${BLUE_LIGHT}, ${BLUE_DEEP})` : 'rgba(255,255,255,0.28)', boxShadow: highlight ? '0 0 18px rgba(79,195,247,0.6)' : 'none' }}
        />
      </div>
    </div>
  )
}

function Stat({ value, suffix, title, rustify, delay }: { value: number; suffix: string; title: string; rustify: number; delay: number }) {
  return (
    <Reveal delay={delay} style={{ padding: '40px 36px', borderRadius: '28px', background: 'linear-gradient(180deg, rgba(255,255,255,0.06), rgba(255,255,255,0.02))', border: '1px solid rgba(255,255,255,0.1)', backdropFilter: 'blur(18px)' }}>
      <div style={{ fontFamily: serif, fontWeight: 800, letterSpacing: '-0.05em', fontSize: 'clamp(4.5rem, 11vw, 8rem)', lineHeight: 0.9, background: `linear-gradient(135deg, #fff 10%, ${BLUE_LIGHT} 55%, ${BLUE_DEEP})`, WebkitBackgroundClip: 'text', backgroundClip: 'text', color: 'transparent' }}>
        <Counter to={value} suffix={suffix} />
      </div>
      <div style={{ fontFamily: sans, fontSize: '19px', marginTop: '10px', color: 'rgba(255,255,255,0.9)' }}>{title}</div>
      <div style={{ display: 'grid', gap: '12px', marginTop: '30px' }}>
        <Bar name="Spotify app" share={100} delay={delay + 0.2} />
        <Bar name="Rustify" share={rustify} highlight delay={delay + 0.5} />
      </div>
    </Reveal>
  )
}

function Performance() {
  return (
    <section id="performance" style={{ position: 'relative', padding: 'clamp(72px, 12vw, 120px) 20px', background: '#04070f', overflow: 'hidden' }}>
      <div aria-hidden="true" style={{ position: 'absolute', left: '50%', top: '30%', width: '1100px', height: '700px', transform: 'translateX(-50%)', background: 'radial-gradient(ellipse, rgba(30,107,229,0.16) 0%, transparent 65%)' }} />
      <div style={{ position: 'relative' }}>
        <Head kicker="Performance" light="Less weight." bold="More music." sub="Measured side by side with the official Spotify desktop app on the same Windows PC." />
        <div className="grid md:grid-cols-2" style={{ gap: '24px', maxWidth: '1000px', margin: '64px auto 0' }}>
          <Stat value={MEMORY_TIMES} suffix="×" title="less memory" rustify={100 / MEMORY_TIMES} delay={0} />
          <Stat value={CPU_LESS} suffix="%" title="less CPU" rustify={100 - CPU_LESS} delay={0.15} />
        </div>
        <Reveal delay={0.2} style={{ maxWidth: '760px', margin: '36px auto 0', textAlign: 'center', fontFamily: sans, fontSize: '13px', lineHeight: 1.7, color: 'rgba(255,255,255,0.5)' }}>
          From the Rustify team's side-by-side test, with the Spotify app as the control. Paused, Rustify redraws about once a second;
          minimised, every few seconds. The test was made before Spotify Soloist was added. Your PC will differ, so check Task Manager yourself. In
          Spotify mode, count <code style={{ color: 'rgba(255,255,255,0.75)' }}>soloist.exe</code> (or the web player's <code style={{ color: 'rgba(255,255,255,0.75)' }}>msedgewebview2.exe</code>) too.
        </Reveal>
      </div>
    </section>
  )
}

/* ---------- Features ---------- */
function Features() {
  return (
    <section id="features" style={{ position: 'relative', padding: 'clamp(72px, 12vw, 120px) 20px', background: 'linear-gradient(to bottom, #04070f, #000)', overflow: 'hidden' }}>
      <Head kicker="Features" light="More than" bold="a new skin" sub="Everything you expect from your Spotify library, plus everything the official app leaves out. Watch it in action." />
      <FeatureTour />
      <Fresh />
    </section>
  )
}

/* ---------- New in this version ---------- */
const FRESH: [string, string][] = [
  ['Comes back after a crash', 'Rustify restarts itself and carries on with your song. Even when the whole PC crashes, you stay signed in.'],
  ['Spotify Soloist', 'Spotify’s own small player, inside Rustify. No browser engine and no Spotify app. Rustify sets it up with you.'],
  ['Pick your Spotify quality', 'From Normal to Lossless. Now Playing shows what Spotify really streams.'],
  ['Keeps playing in the background', 'Minimised or behind other windows, the next song always comes, and the right one is on screen when you’re back.'],
  ['A start-up that just works', 'Your last song, where you left it, at your own volume.'],
  ['Even loudness', 'Quiet and loud Spotify songs at a similar level. Turn it off to hear them exactly as mastered.'],
  ['Exclusive sound output', 'Give Spotify’s player the sound card to itself, with nothing mixed in.'],
  ['YouTube on your phone', 'Your PC finds the song and streams it to Rustify on Android. Pair them once with a code.'],
  ['Marketplace', 'The most popular Spicetify extensions, themes and looks, rebuilt for Rustify.'],
]

function Fresh() {
  return (
    <div style={{ maxWidth: '1120px', margin: 'clamp(64px, 10vw, 110px) auto 0' }}>
      <Reveal style={{ ...eyebrow, textAlign: 'center' }}>New in {VERSION}</Reveal>
      <div className="grid sm:grid-cols-2 lg:grid-cols-3" style={{ gap: '14px', marginTop: '28px' }}>
        {FRESH.map(([t, d], i) => (
          <Reveal key={t} delay={(i % 3) * 0.08} y={24} style={{ padding: '22px 24px', borderRadius: '20px', background: 'rgba(255,255,255,0.035)', border: '1px solid rgba(255,255,255,0.09)' }}>
            <div style={{ fontFamily: serif, fontSize: '19px', fontWeight: 700, letterSpacing: '-0.02em' }}>{t}</div>
            <p style={{ fontFamily: sans, fontSize: '14px', lineHeight: 1.55, color: 'rgba(255,255,255,0.65)', marginTop: '6px' }}>{d}</p>
          </Reveal>
        ))}
      </div>
    </div>
  )
}

/* ---------- Side by side ---------- */
const rows: [string, string, string][] = [
  ['Built with', 'Native Rust, drawn with OpenGL', 'Chromium Embedded Framework'],
  ['Download', `One ${EXE_SIZE} .exe, no installer`, 'Installer plus a browser runtime'],
  ['Memory', `${MEMORY_TIMES}× less`, 'Baseline'],
  ['CPU', `${CPU_LESS}% less`, 'Baseline'],
  ['Lyrics', 'Word by word, glow on held notes', 'Line by line'],
  ['Ad & tracker blocker', 'Rustify Shield, with a live log', '—'],
  ['Works without a Spotify account', 'Free mode: Audius, your files, YouTube', '—'],
  ['Import from other apps', '6 apps + any CSV', '—'],
  ['Rule-based smart playlists', '✓', '—'],
  ['Themes', '6 built in, 126 in the Marketplace, and your own', '—'],
  ['Extensions', '13, plus 10 looks', '—'],
  ['App colours from the album cover', '✓', '—'],
  ['Japanese & Korean lyrics in Latin letters', '✓', '—'],
  ['ListenBrainz scrobbling', '✓', '—'],
]

function Compare() {
  return (
    <section style={{ padding: '40px 16px clamp(72px, 12vw, 120px)', background: '#000' }}>
      <Head kicker="Side by side" light="Rustify vs." bold="the official app" />
      <Reveal style={{ maxWidth: '980px', margin: '56px auto 0', borderRadius: '24px', border: '1px solid rgba(255,255,255,0.1)', overflow: 'hidden', background: 'rgba(255,255,255,0.025)' }}>
        <div role="table" aria-label="Rustify compared with the official Spotify desktop app">
          <div role="row" className="grid grid-cols-2 md:grid-cols-[1.1fr_1.2fr_1fr]" style={{ gap: '14px', padding: '18px clamp(14px, 3vw, 26px)', borderBottom: '1px solid rgba(255,255,255,0.1)', fontFamily: sans, fontSize: '11px', letterSpacing: '0.2em', textTransform: 'uppercase', color: 'rgba(255,255,255,0.5)' }}>
            <span role="columnheader" className="hidden md:block" />
            <span role="columnheader" style={{ color: BLUE_LIGHT, fontWeight: 600, display: 'flex', alignItems: 'center', gap: '8px' }}><Logo size={14} id="cmp-logo" /> Rustify</span>
            <span role="columnheader">Spotify desktop</span>
          </div>
          {rows.map(([k, a, b], i) => (
            <motion.div
              role="row" key={k} className="grid grid-cols-2 md:grid-cols-[1.1fr_1.2fr_1fr]"
              initial={{ opacity: 0, x: -18 }} whileInView={{ opacity: 1, x: 0 }} viewport={{ once: true, amount: 0.6 }}
              transition={{ duration: 0.6, delay: i * 0.04, ease }}
              style={{ padding: '16px clamp(14px, 3vw, 26px)', columnGap: '14px', rowGap: '6px', borderTop: i ? '1px solid rgba(255,255,255,0.05)' : 'none', fontFamily: sans, fontSize: 'clamp(12px, 3.2vw, 14px)', alignItems: 'center' }}
            >
              <span role="cell" className="col-span-2 md:col-span-1 max-md:text-[11px] max-md:uppercase max-md:tracking-[0.14em]" style={{ color: 'rgba(255,255,255,0.6)' }}>{k}</span>
              <span role="cell" style={{ color: '#fff', fontWeight: 500 }}>{a}</span>
              <span role="cell" style={{ color: 'rgba(255,255,255,0.42)' }}>{b}</span>
            </motion.div>
          ))}
        </div>
      </Reveal>
    </section>
  )
}

/* ---------- Spotlights ---------- */
function Spotlight({ kicker, title, text, img, alt, w, h, flip }: { kicker: string; title: string; text: string; img: string; alt: string; w: number; h: number; flip?: boolean }) {
  return (
    <div className="grid md:grid-cols-2 items-center" style={{ gap: '56px', maxWidth: '1120px', margin: '0 auto' }}>
      <motion.div
        className={flip ? 'md:order-2' : ''}
        initial={{ opacity: 0, x: flip ? 60 : -60, rotate: flip ? 2 : -2 }} whileInView={{ opacity: 1, x: 0, rotate: 0 }} viewport={{ once: true, amount: 0.35 }}
        transition={{ duration: 1.1, ease }}
        style={{ position: 'relative' }}
      >
        <div aria-hidden="true" style={{ position: 'absolute', inset: '-10%', background: 'radial-gradient(ellipse, rgba(30,107,229,0.35), transparent 65%)', filter: 'blur(30px)' }} />
        <img src={img} alt={alt} width={w} height={h} loading="lazy" style={{ position: 'relative', width: '100%', height: 'auto', borderRadius: '16px', border: '1px solid rgba(255,255,255,0.1)', boxShadow: '0 30px 90px rgba(0,0,0,0.6)' }} />
      </motion.div>
      <Reveal delay={0.15}>
        <div style={eyebrow}>{kicker}</div>
        <h3 style={{ fontFamily: serif, fontSize: 'clamp(2.1rem, 4.2vw, 3.2rem)', fontWeight: 700, letterSpacing: '-0.035em', lineHeight: 1.02, margin: '16px 0 18px' }}>{title}</h3>
        <p style={{ fontFamily: sans, fontSize: '17px', lineHeight: 1.6, color: 'rgba(255,255,255,0.72)' }}>{text}</p>
      </Reveal>
    </div>
  )
}

function Spotlights() {
  return (
    <section style={{ overflow: 'hidden', padding: '60px 20px clamp(80px, 13vw, 140px)', background: 'linear-gradient(to bottom, #000, #04070f)', display: 'grid', gap: 'clamp(80px, 13vw, 140px)' }}>
      <Spotlight kicker="Full screen" title="Lyrics that breathe." img="/shots/fullscreen.png" w={1400} h={860}
        alt="Full-screen lyrics with the sung words lit up over a background in the cover's colours"
        text="Cover, controls and lyrics on one screen. Each word lights up as it's sung, held notes glow and swell, and the background drifts in the colours of the album art. Select any line to copy it." />
      <Spotlight flip kicker="Mini player" title="Small enough to stay." img="/shots/mini.png" w={470} h={164}
        alt="Rustify's mini player with the cover, song, controls and progress bar"
        text="Pin it on top while you work: a compact bar or a large-artwork card, with the live lyric line and scroll-to-change volume. Your media keys, lock screen and taskbar buttons work too." />
    </section>
  )
}

/* ---------- Download ---------- */
function Download() {
  return (
    <section id="download" style={{ position: 'relative', padding: 'clamp(96px, 14vw, 150px) 20px clamp(110px, 13vw, 130px)', overflow: 'hidden', textAlign: 'center' }}>
      <Aurora dim={0.75} />
      <div style={{ position: 'absolute', inset: 0, background: 'linear-gradient(to bottom, #04070f 0%, rgba(0,0,0,0.25) 30%, rgba(0,0,0,0.35) 70%, #000 100%)' }} />
      <div style={{ position: 'relative', zIndex: 1 }}>
        <Reveal style={{ display: 'flex', justifyContent: 'center' }}><Logo size={64} id="dl-logo" /></Reveal>
        <Reveal delay={0.1}>
          <h2 style={{ fontFamily: serif, margin: '28px 0 0', lineHeight: 0.95, letterSpacing: '-0.045em' }}>
            <span style={{ display: 'block', fontWeight: 300, fontSize: 'clamp(2.8rem, 7vw, 5.6rem)' }}>Take it</span>
            <span style={{ display: 'block', fontWeight: 800, fontSize: 'clamp(2.8rem, 7vw, 5.6rem)' }}>home.</span>
          </h2>
        </Reveal>
        <Reveal delay={0.2}>
          <p style={{ fontFamily: sans, fontSize: '17px', color: 'rgba(255,255,255,0.8)', margin: '20px auto 0', maxWidth: '480px', lineHeight: 1.5 }}>
            Windows, macOS, Linux and Android. One download each: open it and sign in.
          </p>
        </Reveal>
        <Reveal delay={0.3}>
          <DownloadCards />
        </Reveal>
        <div className="grid md:grid-cols-2" style={{ gap: '18px', maxWidth: '820px', margin: '60px auto 0', textAlign: 'left' }}>
          {[
            { t: 'Spotify mode', d: 'Your real library. Needs Spotify Premium and a free Spotify developer app (Spotify\'s rule since February 2026). On Windows and Linux it plays inside Rustify; on Android, Rustify drives the Spotify app (Spotify\'s players for other apps only run on computers).', link: { href: `${GITHUB_URL}#getting-started`, text: 'Setup guide' } },
            { t: 'Free mode', d: 'Needs nothing. Full songs from Audius and your own music files, played by Rustify itself, plus the optional YouTube bridge on your computer, which can stream to your phone too. Playlists stay on your device.' },
          ].map((m, i) => (
            <Reveal key={m.t} delay={0.1 * i} style={{ padding: '26px 26px', borderRadius: '22px', background: 'rgba(0,0,0,0.35)', border: '1px solid rgba(255,255,255,0.12)', backdropFilter: 'blur(14px)' }}>
              <div style={{ fontFamily: serif, fontSize: '20px', fontWeight: 600 }}>{m.t}</div>
              <p style={{ fontFamily: sans, fontSize: '14px', lineHeight: 1.65, color: 'rgba(255,255,255,0.65)', marginTop: '8px' }}>{m.d}</p>
              {m.link && <a href={m.link.href} target="_blank" rel="noreferrer" style={{ display: 'inline-block', marginTop: '12px', fontFamily: sans, fontSize: '13px', color: BLUE_LIGHT, textDecoration: 'none' }}>{m.link.text} →</a>}
            </Reveal>
          ))}
        </div>
        <Reveal delay={0.2} style={{ fontFamily: sans, fontSize: '12.5px', color: 'rgba(255,255,255,0.45)', marginTop: '28px', lineHeight: 1.6 }}>
          New apps aren't known to Windows yet. If SmartScreen appears, click <b style={{ color: 'rgba(255,255,255,0.7)' }}>More info → Run anyway</b>.
          <br />
          On Android, open the file and allow your browser to <b style={{ color: 'rgba(255,255,255,0.7)' }}>install unknown apps</b> when asked.
          <br />
          On a Mac, the first time, right-click Rustify and choose <b style={{ color: 'rgba(255,255,255,0.7)' }}>Open</b> (it isn't from the App Store). On Linux, unpack it and run <b style={{ color: 'rgba(255,255,255,0.7)' }}>./install.sh</b>.
        </Reveal>
      </div>
    </section>
  )
}

/* ---------- Footer ---------- */
function SiteFooter() {
  const small: React.CSSProperties = { fontFamily: sans, fontSize: '13px', lineHeight: 1.7, color: 'rgba(255,255,255,0.5)' }
  const h: React.CSSProperties = { fontFamily: sans, fontSize: '11px', fontWeight: 600, letterSpacing: '0.24em', textTransform: 'uppercase', color: 'rgba(255,255,255,0.8)', marginBottom: '10px' }
  return (
    <footer style={{ background: '#000', borderTop: '1px solid rgba(255,255,255,0.08)', padding: '70px 24px 40px' }}>
      <div className="grid md:grid-cols-3" style={{ gap: '44px', maxWidth: '1120px', margin: '0 auto' }}>
        <div>
          <div style={{ display: 'flex', alignItems: 'center', gap: '10px' }}>
            <Logo size={26} id="ft-logo" />
            <span style={{ fontFamily: sans, fontSize: '15px', fontWeight: 500, letterSpacing: '0.28em', textTransform: 'uppercase' }}>Rustify</span>
          </div>
          <p style={{ fontFamily: sans, fontSize: '16px', color: 'rgba(255,255,255,0.75)', marginTop: '16px' }}>Your music. Your experience.</p>
          <p style={{ ...small, marginTop: '14px' }}>Created by <span style={{ color: 'rgba(255,255,255,0.85)' }}>Trampis · Gvnx · Claude</span></p>
        </div>
        <div id="privacy" style={{ scrollMarginTop: '100px' }}>
          <div style={h}>Privacy</div>
          <p style={small}>
            Rustify has no servers and no analytics. Your Spotify sign-in is encrypted on your computer, and your history and stats
            stay in a file on your PC. The app talks only to the services you use: Spotify, LRCLIB for lyrics, this site to look for updates (you can turn that off) and, if you turn them on, Audius,
            YouTube through your yt-dlp, ListenBrainz, Last.fm, Discord and lyric translation. This site sets no cookies and loads nothing from other sites.
          </p>
        </div>
        <div id="terms" style={{ scrollMarginTop: '100px' }}>
          <div style={h}>Terms</div>
          <p style={small}>
            Rustify is free and provided as is, without warranty. It's an independent project, not affiliated with or endorsed by Spotify AB;
            Spotify is a trademark of Spotify AB. Spotify mode follows Spotify's Developer Terms. The optional YouTube bridge is for personal use
            with your own yt-dlp, and following YouTube's terms is up to you.
          </p>
        </div>
      </div>
      <div style={{ ...small, fontSize: '11px', letterSpacing: '0.16em', textTransform: 'uppercase', textAlign: 'center', marginTop: '56px', color: 'rgba(255,255,255,0.35)' }}>
        Rustify {VERSION} · Music, refined.
      </div>
      {/* room for the bottom dock on phones */}
      <div className="md:hidden" style={{ height: 76 }} />
    </footer>
  )
}

export default function Sections() {
  return (
    <main>
      <Showcase />
      <Performance />
      <Features />
      <Compare />
      <Spotlights />
      <Download />
      <SiteFooter />
    </main>
  )
}

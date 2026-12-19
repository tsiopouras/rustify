import { useEffect, useRef, useState } from 'react'
import { AnimatePresence, motion, useInView } from 'framer-motion'
import Logo from './Logo'
import { BLUE_DEEP, BLUE_LIGHT, BODY, DISPLAY } from '../brand'

const ease = [0.22, 1, 0.36, 1] as const
const SCENE_MS = 7000
const mono = "ui-monospace, 'Cascadia Code', Consolas, monospace"

/* ---------- small helpers ---------- */
// Advances 0 → ms.length as each delay passes; restarts when the scene remounts.
function useTimeline(ms: number[]) {
  const [step, setStep] = useState(0)
  useEffect(() => {
    const ts = ms.map((m, i) => setTimeout(() => setStep(i + 1), m))
    return () => ts.forEach(clearTimeout)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])
  return step
}
function useTick(every: number) {
  const [n, setN] = useState(0)
  useEffect(() => { const t = setInterval(() => setN((v) => v + 1), every); return () => clearInterval(t) }, [every])
  return n
}
function useCount(to: number, ms = 1400, start = true) {
  const [v, setV] = useState(0)
  useEffect(() => {
    if (!start) return
    let raf = 0; const t0 = performance.now()
    const step = (t: number) => { const k = Math.min(1, (t - t0) / ms); setV(Math.round(to * (1 - Math.pow(1 - k, 3)))); if (k < 1) raf = requestAnimationFrame(step) }
    raf = requestAnimationFrame(step)
    return () => cancelAnimationFrame(raf)
  }, [to, ms, start])
  return v
}

type Song = { t: string; a: string; c: [string, string] }
const SONGS: Song[] = [
  { t: 'Crystal Horizons', a: 'Juniper & Ash', c: ['#4ade80', '#0f766e'] },
  { t: 'Late Night Drive', a: 'Neon Coast', c: ['#8b5cf6', '#3730a3'] },
  { t: 'Ember Hearts', a: 'Hollow Pines', c: ['#fb923c', '#be123c'] },
  { t: 'Glass Shadows', a: 'Velvet Sun', c: ['#facc15', '#a16207'] },
  { t: 'Northern Gardens', a: 'Mira Vale', c: ['#f87171', '#9f1239'] },
  { t: 'Focus Flow', a: 'Lumen', c: ['#f472b6', '#7e22ce'] },
]

// Rustify's generated covers: a gradient with two white rings.
function Cover({ c, size, r = 8 }: { c: [string, string]; size: number; r?: number }) {
  const ring = Math.max(1.5, size / 36)
  return (
    <div style={{ width: size, height: size, borderRadius: r, background: `linear-gradient(135deg, ${c[0]}, ${c[1]})`, position: 'relative', overflow: 'hidden', flexShrink: 0 }}>
      <div style={{ position: 'absolute', width: '58%', height: '58%', left: '-4%', top: '26%', border: `${ring}px solid rgba(255,255,255,0.92)`, borderRadius: '50%' }} />
      <div style={{ position: 'absolute', width: '66%', height: '66%', left: '36%', top: '6%', border: `${ring}px solid rgba(255,255,255,0.92)`, borderRadius: '50%' }} />
    </div>
  )
}

const ICON: Record<string, string> = {
  home: 'M11.3 4.6 4.7 10.1c-.44.37-.7.92-.7 1.5V19a1.6 1.6 0 001.6 1.6H9v-4.4a3 3 0 016 0v4.4h3.4A1.6 1.6 0 0020 19v-7.4c0-.58-.26-1.13-.7-1.5l-6.6-5.5a1.1 1.1 0 00-1.4 0Z',
  search: 'M10.5 4a6.5 6.5 0 104.1 11.5l4.2 4.2 1.4-1.4-4.2-4.2A6.5 6.5 0 0010.5 4Zm0 2a4.5 4.5 0 110 9 4.5 4.5 0 010-9Z',
  library: 'M5 4h2v16H5zM10 4h2v16h-2zM14.6 4.8l1.9-.6 4.4 15-1.9.6z',
  top: 'M5 20v-8h3v8zM10.5 20V5h3v15zM16 20v-6h3v6z',
  shield: 'M12 3l7 3v5c0 4.5-3 8.3-7 10-4-1.7-7-5.5-7-10V6z',
  settings: 'M12 8.5a3.5 3.5 0 110 7 3.5 3.5 0 010-7ZM10.6 3h2.8l.5 2.3 1.6.9 2.2-.8 1.4 2.4-1.7 1.6v1.8l1.7 1.6-1.4 2.4-2.2-.8-1.6.9-.5 2.3h-2.8l-.5-2.3-1.6-.9-2.2.8-1.4-2.4 1.7-1.6v-1.8L4.9 7.8l1.4-2.4 2.2.8 1.6-.9z',
}
function Glyph({ d, size = 16, color = 'currentColor' }: { d: string; size?: number; color?: string }) {
  return <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true"><path d={d} fill={color} /></svg>
}

const panel: React.CSSProperties = { background: 'rgba(255,255,255,0.045)', border: '1px solid rgba(255,255,255,0.07)', borderRadius: 14 }
const h: React.CSSProperties = { fontFamily: DISPLAY, fontWeight: 700, letterSpacing: '-0.02em', color: '#fff' }
const muted: React.CSSProperties = { fontFamily: BODY, fontSize: 12, color: 'rgba(255,255,255,0.5)' }

/* ---------- scenes ---------- */
const LYRICS = ['Turn it up and sing along', 'I keep on chasing crystal skies', 'Under the city lights tonight', 'Every signal fades to gold', 'And we hold ooooon', 'Running out of time']
const HELD = 4

function LyricsScene() {
  const idx = useTick(2100) % LYRICS.length
  const LH = 46
  return (
    <div style={{ position: 'absolute', inset: 0, display: 'flex', alignItems: 'center', gap: 34, padding: '0 34px', overflow: 'hidden' }}>
      <motion.div aria-hidden="true" animate={{ x: [0, 60, -30, 0], y: [0, -40, 30, 0] }} transition={{ duration: 14, repeat: Infinity, ease: 'easeInOut' }}
        style={{ position: 'absolute', width: 520, height: 520, left: -120, top: -140, borderRadius: '50%', background: 'radial-gradient(circle, rgba(74,222,128,0.42), transparent 65%)' }} />
      <motion.div aria-hidden="true" animate={{ x: [0, -50, 20, 0], y: [0, 30, -20, 0] }} transition={{ duration: 17, repeat: Infinity, ease: 'easeInOut' }}
        style={{ position: 'absolute', width: 560, height: 560, right: -180, bottom: -220, borderRadius: '50%', background: 'radial-gradient(circle, rgba(15,118,110,0.55), transparent 65%)' }} />
      <div className="hidden sm:block" style={{ position: 'relative', flexShrink: 0, textAlign: 'center' }}>
        <div style={{ boxShadow: '0 20px 50px rgba(0,0,0,0.45)', borderRadius: 12 }}><Cover c={SONGS[0].c} size={170} r={12} /></div>
        <div style={{ ...h, fontSize: 17, marginTop: 14 }}>{SONGS[0].t}</div>
        <div style={muted}>{SONGS[0].a}</div>
      </div>
      <div style={{ position: 'relative', flex: 1, height: LH * 5, overflow: 'hidden', maskImage: 'linear-gradient(to bottom, transparent, #000 22%, #000 78%, transparent)' }}>
        <motion.div animate={{ y: LH * 2 - idx * LH }} transition={{ duration: 0.7, ease }}>
          {LYRICS.map((line, i) => {
            const active = i === idx
            const dist = Math.abs(i - idx)
            return (
              <motion.div key={line} animate={{ opacity: active ? 1 : Math.max(0.12, 0.42 - dist * 0.1), scale: active ? 1 : 0.95 }} transition={{ duration: 0.5 }}
                style={{ ...h, height: LH, display: 'flex', alignItems: 'center', fontSize: 'clamp(13px, 2.3vw, 26px)', transformOrigin: 'left center', position: 'relative', whiteSpace: 'nowrap' }}>
                <span style={{ color: active ? 'rgba(255,255,255,0.32)' : '#fff' }}>{line}</span>
                {active && (
                  <motion.span key={idx} aria-hidden="true"
                    initial={{ clipPath: 'inset(0 100% 0 0)' }}
                    animate={i === HELD
                      ? { clipPath: ['inset(0 100% 0 0)', 'inset(0 48% 0 0)', 'inset(0 0% 0 0)'], textShadow: ['0 0 0 rgba(255,255,255,0)', '0 0 18px rgba(255,255,255,0.9)', '0 0 6px rgba(255,255,255,0.4)'], scale: [1, 1.06, 1] }
                      : { clipPath: 'inset(0 0% 0 0)' }}
                    transition={{ duration: 1.8, ease: 'linear', times: i === HELD ? [0, 0.25, 1] : undefined }}
                    style={{ position: 'absolute', left: 0, color: '#fff', transformOrigin: 'left center' }}>
                    {line}
                  </motion.span>
                )}
              </motion.div>
            )
          })}
        </motion.div>
      </div>
    </div>
  )
}

const HOSTS = [
  { host: 'api.spotify.com', kind: 'Spotify', blocked: false },
  { host: 'ads.doubleclick.net', kind: 'Ads', blocked: true },
  { host: 'lrclib.net', kind: 'Lyrics', blocked: false },
  { host: 'analytics.tiktok.com', kind: 'Tracker', blocked: true },
  { host: 'i.scdn.co', kind: 'Artwork', blocked: false },
  { host: 'connect.facebook.net', kind: 'Tracker', blocked: true },
  { host: 'sentry.io', kind: 'Telemetry', blocked: true },
  { host: 'api.audius.co', kind: 'Free mode', blocked: false },
  { host: 'pagead2.googlesyndication.com', kind: 'Ads', blocked: true },
]
function ShieldScene() {
  const n = useTick(700)
  const rows = Array.from({ length: Math.min(n + 1, 7) }, (_, k) => { const id = n - k; return { id, ...HOSTS[((id % HOSTS.length) + HOSTS.length) % HOSTS.length] } })
  const blocked = 1284 + Array.from({ length: n + 1 }, (_, k) => HOSTS[k % HOSTS.length].blocked).filter(Boolean).length
  return (
    <div style={{ position: 'absolute', inset: 0, padding: '24px 26px', display: 'flex', flexDirection: 'column', gap: 16 }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
        <div style={{ width: 38, height: 38, borderRadius: 12, display: 'grid', placeItems: 'center', background: `linear-gradient(135deg, ${BLUE_LIGHT}, ${BLUE_DEEP})` }}><Glyph d={ICON.shield} size={20} color="#fff" /></div>
        <div style={{ flex: 1 }}>
          <div style={{ ...h, fontSize: 20 }}>Rustify Shield</div>
          <div style={muted}>Every connection the app makes, live</div>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, ...muted }}>Strict mode
          <div style={{ width: 34, height: 20, borderRadius: 99, background: BLUE_DEEP, position: 'relative' }}><div style={{ position: 'absolute', right: 2, top: 2, width: 16, height: 16, borderRadius: 99, background: '#fff' }} /></div>
        </div>
      </div>
      <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
        <div style={{ ...panel, padding: '12px 16px' }}><div style={muted}>Blocked today</div><div style={{ ...h, fontSize: 26, color: '#fca5a5' }}>{blocked.toLocaleString('en-US')}</div></div>
        <div style={{ ...panel, padding: '12px 16px' }}><div style={muted}>Allowed</div><div style={{ ...h, fontSize: 26 }}>{(312 + n - (blocked - 1284)).toLocaleString('en-US')}</div></div>
      </div>
      <div style={{ ...panel, flex: 1, overflow: 'hidden', padding: '4px 0' }}>
        <AnimatePresence initial={false}>
          {rows.map((r) => (
            <motion.div key={r.id} layout initial={{ opacity: 0, x: -24 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0 }} transition={{ duration: 0.4, ease }}
              style={{ display: 'flex', alignItems: 'center', gap: 12, padding: '8px 16px', fontSize: 12.5 }}>
              <span style={{ width: 7, height: 7, borderRadius: 9, background: r.blocked ? '#f87171' : BLUE_LIGHT, boxShadow: `0 0 10px ${r.blocked ? '#f87171' : BLUE_LIGHT}` }} />
              <span style={{ fontFamily: mono, color: r.blocked ? 'rgba(255,255,255,0.55)' : '#fff', flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', textDecoration: r.blocked ? 'line-through' : 'none' }}>{r.host}</span>
              <span style={{ ...muted, width: 70 }}>{r.kind}</span>
              <span style={{ fontFamily: BODY, fontSize: 11, fontWeight: 600, padding: '3px 9px', borderRadius: 99, color: r.blocked ? '#fecaca' : '#bae6fd', background: r.blocked ? 'rgba(248,113,113,0.16)' : 'rgba(79,195,247,0.14)' }}>{r.blocked ? 'Blocked' : 'Allowed'}</span>
            </motion.div>
          ))}
        </AnimatePresence>
      </div>
    </div>
  )
}

const RESULTS = [
  { t: 'Midnight City (Live)', a: 'Neon Coast', src: 'Audius', col: '#c026d3', c: SONGS[1].c },
  { t: 'Midnight City', a: 'Velvet Sun', src: 'YouTube', col: '#ef4444', c: SONGS[3].c },
  { t: 'Midnight City', a: 'Your music · FLAC 24-bit', src: 'Local', col: BLUE_DEEP, c: SONGS[0].c },
  { t: 'Midnight Rain', a: 'Mira Vale', src: 'Audius', col: '#c026d3', c: SONGS[4].c },
]
function FreeScene() {
  const query = 'midnight city'
  const typed = Math.min(query.length, useTick(85))
  const step = useTimeline([1500, 3300])
  return (
    <div style={{ position: 'absolute', inset: 0, padding: '24px 26px' }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 10, height: 42, padding: '0 16px', borderRadius: 99, background: 'rgba(255,255,255,0.07)', border: '1px solid rgba(255,255,255,0.1)' }}>
        <Glyph d={ICON.search} color="rgba(255,255,255,0.6)" />
        <span style={{ fontFamily: BODY, fontSize: 14 }}>{query.slice(0, typed)}<motion.span animate={{ opacity: [1, 0] }} transition={{ duration: 0.6, repeat: Infinity }} style={{ color: BLUE_LIGHT }}>|</motion.span></span>
        <span style={{ marginLeft: 'auto', fontFamily: BODY, fontSize: 11, fontWeight: 600, color: '#bae6fd', background: 'rgba(79,195,247,0.14)', padding: '4px 10px', borderRadius: 99 }}>Free mode · no account</span>
      </div>
      <div style={{ ...muted, margin: '20px 4px 10px' }}>Songs</div>
      <div style={{ display: 'grid', gap: 6 }}>
        {step >= 1 && RESULTS.map((r, i) => {
          const playing = step >= 2 && i === 2
          return (
            <motion.div key={i} initial={{ opacity: 0, y: 14 }} animate={{ opacity: 1, y: 0, backgroundColor: playing ? 'rgba(79,195,247,0.12)' : 'rgba(255,255,255,0.03)' }} transition={{ duration: 0.5, delay: i * 0.12, ease }}
              style={{ display: 'flex', alignItems: 'center', gap: 12, padding: '8px 10px', borderRadius: 12, border: `1px solid ${playing ? 'rgba(79,195,247,0.35)' : 'transparent'}` }}>
              <Cover c={r.c} size={40} r={7} />
              <div style={{ flex: 1, minWidth: 0 }}>
                <div style={{ fontFamily: BODY, fontSize: 14, fontWeight: 600, color: playing ? BLUE_LIGHT : '#fff' }}>{r.t}</div>
                <div style={muted}>{r.a}</div>
              </div>
              {playing && <div style={{ display: 'flex', gap: 2, alignItems: 'flex-end', height: 14 }}>{[0, 1, 2].map((k) => <span key={k} className="viz" style={{ width: 3, height: 14, background: BLUE_LIGHT, borderRadius: 2, animationDelay: `${k * 0.15}s` }} />)}</div>}
              <span className="hidden sm:inline" style={{ fontFamily: BODY, fontSize: 11, color: 'rgba(255,255,255,0.55)' }}>Full song</span>
              <span style={{ fontFamily: BODY, fontSize: 11, fontWeight: 600, padding: '3px 9px', borderRadius: 99, color: '#fff', background: r.col }}>{r.src}</span>
            </motion.div>
          )
        })}
      </div>
    </div>
  )
}

const APPS = [
  { n: 'Spotify', g: ['#1ed760', '#169c46'] }, { n: 'Apple Music', g: ['#fc5c7d', '#fa2d48'] }, { n: 'YouTube Music', g: ['#ff4e45', '#d40000'] }, { n: 'SoundCloud', g: ['#ff8800', '#ff3300'] },
  { n: 'Deezer', g: ['#b45cff', '#7b2bff'] }, { n: 'Amazon Music', g: ['#4de0e8', '#1597c9'] }, { n: 'Audius', g: ['#e04ff0', '#7e1bcc'] }, { n: 'CSV file', g: ['#94a3b8', '#475569'] },
]
function ImportScene() {
  const step = useTimeline([700, 1300, 2700, 5000])
  const url = 'music.apple.com/playlist/road-trip'
  const typed = useTick(45)
  const matched = useCount(42, 2100, step >= 3)
  return (
    <div style={{ position: 'absolute', inset: 0, padding: '24px 26px', display: 'flex', flexDirection: 'column', gap: 16 }}>
      <div><div style={{ ...h, fontSize: 20 }}>Import a playlist</div><div style={muted}>Pick the app, then paste a link or drop a CSV</div></div>
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(4, 1fr)', gap: 10 }}>
        {APPS.map((a, i) => {
          const picked = step >= 1 && i === 1
          return (
            <motion.div key={a.n} animate={{ scale: picked ? 1.04 : 1, borderColor: picked ? 'rgba(252,92,125,0.7)' : 'rgba(255,255,255,0.07)', opacity: step >= 1 && !picked ? 0.55 : 1 }} transition={{ duration: 0.35 }}
              style={{ ...panel, padding: '12px 6px', display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 8 }}>
              <div style={{ width: 30, height: 30, borderRadius: 9, background: `linear-gradient(135deg, ${a.g[0]}, ${a.g[1]})`, display: 'grid', placeItems: 'center', fontFamily: DISPLAY, fontWeight: 800, fontSize: 14 }}>{a.n[0]}</div>
              <div style={{ fontFamily: BODY, fontSize: 11, color: 'rgba(255,255,255,0.8)', textAlign: 'center' }}>{a.n}</div>
            </motion.div>
          )
        })}
      </div>
      <AnimatePresence>
        {step >= 2 && (
          <motion.div initial={{ opacity: 0, y: 16 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.5, ease }} style={{ ...panel, padding: 16, display: 'grid', gap: 12 }}>
            <div style={{ fontFamily: mono, fontSize: 12.5, padding: '9px 12px', borderRadius: 9, background: 'rgba(0,0,0,0.35)', color: '#fff' }}>
              {url.slice(0, Math.max(0, typed - 30))}<span style={{ color: BLUE_LIGHT }}>|</span>
            </div>
            {step >= 3 && (
              <div>
                <div style={{ display: 'flex', justifyContent: 'space-between', ...muted, marginBottom: 6 }}>
                  <span>{step >= 4 ? 'Done: Road Trip is in your library' : 'Matching songs…'}</span><span>{matched} / 42</span>
                </div>
                <div style={{ height: 6, borderRadius: 99, background: 'rgba(255,255,255,0.08)', overflow: 'hidden' }}>
                  <div style={{ height: '100%', width: `${(matched / 42) * 100}%`, background: `linear-gradient(90deg, ${BLUE_LIGHT}, ${BLUE_DEEP})`, borderRadius: 99 }} />
                </div>
              </div>
            )}
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  )
}

function SmartScene() {
  const step = useTimeline([500, 1100, 1700, 2300])
  const rules = ['Played 5+ times', 'In the last 30 days', 'Most played first']
  const plays = [31, 27, 22, 19, 14]
  return (
    <div style={{ position: 'absolute', inset: 0, padding: '24px 26px', display: 'flex', gap: 22 }}>
      <div style={{ width: 120, flexShrink: 0 }} className="hidden sm:block">
        <div style={{ width: 120, height: 120, borderRadius: 14, background: `linear-gradient(135deg, ${BLUE_LIGHT}, #6d28d9)`, display: 'grid', placeItems: 'center', boxShadow: '0 16px 40px rgba(0,0,0,0.4)' }}>
          <svg width="46" height="46" viewBox="0 0 24 24" fill="none" stroke="#fff" strokeWidth="1.6" strokeLinejoin="round"><path d="M12 3l1.9 5.1L19 10l-5.1 1.9L12 17l-1.9-5.1L5 10l5.1-1.9z" /></svg>
        </div>
      </div>
      <div style={{ flex: 1, minWidth: 0 }}>
        <div style={muted}>Smart playlist</div>
        <div style={{ ...h, fontSize: 30, marginBottom: 12 }}>On repeat</div>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8, minHeight: 30 }}>
          {rules.map((r, i) => step > i && (
            <motion.span key={r} initial={{ opacity: 0, scale: 0.7 }} animate={{ opacity: 1, scale: 1 }} transition={{ type: 'spring', stiffness: 380, damping: 22 }}
              style={{ fontFamily: BODY, fontSize: 12, fontWeight: 500, padding: '6px 12px', borderRadius: 99, background: 'rgba(79,195,247,0.14)', border: '1px solid rgba(79,195,247,0.35)', color: '#e0f2fe' }}>{r}</motion.span>
          ))}
        </div>
        <div style={{ display: 'grid', gap: 4, marginTop: 16 }}>
          {step >= 4 && SONGS.slice(0, 5).map((s, i) => (
            <motion.div key={s.t} initial={{ opacity: 0, x: 20 }} animate={{ opacity: 1, x: 0 }} transition={{ duration: 0.45, delay: i * 0.12, ease }}
              style={{ display: 'flex', alignItems: 'center', gap: 12, padding: '6px 8px', borderRadius: 10, background: 'rgba(255,255,255,0.03)' }}>
              <span style={{ ...muted, width: 14 }}>{i + 1}</span>
              <Cover c={s.c} size={32} r={6} />
              <div style={{ flex: 1, minWidth: 0 }}><div style={{ fontFamily: BODY, fontSize: 13, fontWeight: 600 }}>{s.t}</div><div style={{ ...muted, fontSize: 11 }}>{s.a}</div></div>
              <span style={{ ...muted }}>{plays[i]} plays</span>
            </motion.div>
          ))}
        </div>
      </div>
    </div>
  )
}

function RewindScene() {
  const slide = Math.min(2, Math.floor(useTick(100) / 22))
  const minutes = useCount(48213, 1500)
  const bgs = ['linear-gradient(160deg, #1e6be5, #6d28d9)', 'linear-gradient(160deg, #0f766e, #1e3a8a)', 'linear-gradient(160deg, #7e22ce, #be123c)']
  return (
    <div style={{ position: 'absolute', inset: 0, display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 40, padding: 24 }}>
      <motion.div animate={{ background: bgs[slide] }} transition={{ duration: 0.8 }}
        style={{ width: 230, height: 380, borderRadius: 22, padding: 18, position: 'relative', overflow: 'hidden', boxShadow: '0 30px 70px rgba(0,0,0,0.5)', display: 'flex', flexDirection: 'column' }}>
        <div style={{ display: 'flex', gap: 4 }}>
          {[0, 1, 2].map((k) => (
            <div key={k} style={{ flex: 1, height: 3, borderRadius: 9, background: 'rgba(255,255,255,0.3)', overflow: 'hidden' }}>
              <motion.div initial={false} animate={{ width: k < slide ? '100%' : k === slide ? '100%' : '0%' }} transition={{ duration: k === slide ? 2.2 : 0, ease: 'linear' }} style={{ height: '100%', background: '#fff' }} />
            </div>
          ))}
        </div>
        <div style={{ fontFamily: BODY, fontSize: 10, fontWeight: 600, letterSpacing: '0.2em', textTransform: 'uppercase', marginTop: 14, opacity: 0.8 }}>Rustify Rewind 2026</div>
        <AnimatePresence mode="wait">
          <motion.div key={slide} initial={{ opacity: 0, y: 24, scale: 0.96 }} animate={{ opacity: 1, y: 0, scale: 1 }} exit={{ opacity: 0, y: -20 }} transition={{ duration: 0.5, ease }}
            style={{ flex: 1, display: 'flex', flexDirection: 'column', justifyContent: 'center' }}>
            {slide === 0 && <><div style={{ fontFamily: BODY, fontSize: 13, opacity: 0.85 }}>You listened for</div><div style={{ ...h, fontSize: 44, fontWeight: 800, lineHeight: 1 }}>{minutes.toLocaleString('en-US')}</div><div style={{ fontFamily: BODY, fontSize: 13, opacity: 0.85 }}>minutes this year</div></>}
            {slide === 1 && <><div style={{ fontFamily: BODY, fontSize: 13, opacity: 0.85, marginBottom: 12 }}>Your top artist</div><Cover c={SONGS[0].c} size={120} r={60} /><div style={{ ...h, fontSize: 26, marginTop: 12 }}>Juniper & Ash</div><div style={{ fontFamily: BODY, fontSize: 12, opacity: 0.8 }}>1,204 plays · top 1% of listeners</div></>}
            {slide === 2 && <><div style={{ fontFamily: BODY, fontSize: 13, opacity: 0.85 }}>Your listening personality</div><div style={{ ...h, fontSize: 36, fontWeight: 800, lineHeight: 1.02, margin: '8px 0' }}>The Night Owl</div><div style={{ fontFamily: BODY, fontSize: 12, opacity: 0.85 }}>Most of your music happens after 10 pm.</div></>}
          </motion.div>
        </AnimatePresence>
      </motion.div>
      <div className="hidden md:block" style={{ maxWidth: 220 }}>
        <div style={{ ...h, fontSize: 22 }}>Your year, as a story.</div>
        <p style={{ ...muted, fontSize: 13, lineHeight: 1.6, marginTop: 8 }}>Top songs, artists, albums and genres, new discoveries, your biggest day and a card to share. Out the same day as Wrapped, counting everything you played in Rustify.</p>
      </div>
    </div>
  )
}

const BANDS = ['32', '64', '125', '250', '500', '1k', '2k', '4k', '8k', '16k']
const PRESETS: [string, number[]][] = [
  ['Flat', [0, 0, 0, 0, 0, 0, 0, 0, 0, 0]], ['Bass boost', [7, 6, 4, 2, 0, -1, 0, 0, 1, 1]],
  ['Vocal', [-2, -1, 0, 2, 5, 5, 3, 1, 0, -1]], ['Electronic', [6, 5, 1, 0, -2, 0, 1, 3, 5, 6]],
]
function SoundScene() {
  const p = useTick(1500) % PRESETS.length
  return (
    <div style={{ position: 'absolute', inset: 0, padding: '24px 26px', display: 'flex', flexDirection: 'column', gap: 16 }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
        <div style={{ ...h, fontSize: 20, marginRight: 'auto' }}>Equalizer</div>
        {PRESETS.map(([n], i) => (
          <span key={n} style={{ fontFamily: BODY, fontSize: 12, fontWeight: 500, padding: '5px 11px', borderRadius: 99, transition: 'all .3s', background: i === p ? BLUE_DEEP : 'rgba(255,255,255,0.06)', color: i === p ? '#fff' : 'rgba(255,255,255,0.6)' }}>{n}</span>
        ))}
      </div>
      <div style={{ ...panel, padding: '16px 14px 10px', display: 'grid', gridTemplateColumns: 'repeat(10, 1fr)', gap: 4, height: 170 }}>
        {BANDS.map((b, i) => {
          const v = PRESETS[p][1][i]
          return (
            <div key={b} style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 6 }}>
              <div style={{ position: 'relative', flex: 1, width: 4, borderRadius: 9, background: 'rgba(255,255,255,0.1)' }}>
                <motion.div animate={{ top: `${50 - (v / 12) * 50}%`, height: `${Math.abs(v / 12) * 50}%` }} transition={{ type: 'spring', stiffness: 160, damping: 18 }}
                  style={{ position: 'absolute', left: 0, right: 0, background: BLUE_LIGHT, borderRadius: 9, ...(v < 0 ? { top: '50%' } : {}) }} />
                <motion.div animate={{ top: `${50 - (v / 12) * 50}%` }} transition={{ type: 'spring', stiffness: 160, damping: 18 }}
                  style={{ position: 'absolute', left: '50%', width: 14, height: 14, marginLeft: -7, marginTop: -7, borderRadius: 99, background: '#fff', boxShadow: '0 0 12px rgba(79,195,247,0.8)' }} />
              </div>
              <span style={{ ...muted, fontSize: 10 }}>{b}</span>
            </div>
          )
        })}
      </div>
      <div style={{ display: 'flex', alignItems: 'flex-end', gap: 3, height: 46 }} aria-hidden="true">
        {Array.from({ length: 48 }, (_, i) => (
          <span key={i} className="viz" style={{ flex: 1, height: '100%', borderRadius: 3, background: `linear-gradient(to top, ${BLUE_DEEP}, ${BLUE_LIGHT})`, animationDuration: `${0.55 + ((i * 37) % 9) / 10}s`, animationDelay: `${((i * 53) % 10) / 20}s` }} />
        ))}
      </div>
      <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap' }}>
        {['Karaoke · singer reduced', 'Crossfade · 6 s', 'Volume levelling'].map((t) => (
          <span key={t} style={{ fontFamily: BODY, fontSize: 12, padding: '6px 12px', borderRadius: 99, background: 'rgba(79,195,247,0.12)', color: '#e0f2fe' }}>✓ {t}</span>
        ))}
      </div>
    </div>
  )
}

const ACCENTS = ['#3b9cf0', '#f97316', '#f43f5e', '#8b5cf6', '#10b981', '#eab308', '#22d3ee', '#ec4899']
const THEMES = ['#121418', '#0c1222', '#15101c', '#0e1512', '#18120f', '#0a0a0a']
function ThemesScene() {
  const t = useTick(1100)
  const accent = ACCENTS[t % ACCENTS.length]
  const theme = THEMES[Math.floor(t / 2) % THEMES.length]
  return (
    <div style={{ position: 'absolute', inset: 0, padding: '22px 26px', display: 'flex', gap: 22 }}>
      <motion.div animate={{ backgroundColor: theme }} transition={{ duration: 0.6 }}
        style={{ flex: 1, borderRadius: 16, border: '1px solid rgba(255,255,255,0.08)', padding: 16, display: 'flex', gap: 12, minWidth: 0 }}>
        <div style={{ width: 92, display: 'grid', alignContent: 'start', gap: 6 }} className="hidden sm:grid">
          {['Home', 'Search', 'Your Top', 'Shield'].map((n, i) => (
            <motion.div key={n} animate={{ backgroundColor: i === 0 ? `${accent}33` : 'rgba(0,0,0,0)', color: i === 0 ? accent : 'rgba(255,255,255,0.6)' }} transition={{ duration: 0.5 }}
              style={{ fontFamily: BODY, fontSize: 12, fontWeight: 600, padding: '7px 10px', borderRadius: 8 }}>{n}</motion.div>
          ))}
        </div>
        <div style={{ flex: 1, minWidth: 0 }}>
          <div style={{ ...h, fontSize: 18, marginBottom: 10 }}>Good evening</div>
          <motion.div animate={{ background: `linear-gradient(120deg, ${accent}55, ${accent}18)` }} transition={{ duration: 0.6 }}
            style={{ borderRadius: 12, padding: 12, display: 'flex', alignItems: 'center', gap: 12 }}>
            <Cover c={SONGS[0].c} size={54} r={8} />
            <div style={{ flex: 1, minWidth: 0 }}><div style={{ fontFamily: BODY, fontSize: 10, letterSpacing: '0.14em', color: 'rgba(255,255,255,0.7)' }}>NOW PLAYING</div><div style={{ fontFamily: BODY, fontSize: 14, fontWeight: 700 }}>Crystal Horizons</div></div>
            <motion.div animate={{ backgroundColor: accent }} transition={{ duration: 0.5 }} style={{ width: 32, height: 32, borderRadius: 99, display: 'grid', placeItems: 'center' }}><div style={{ width: 9, height: 11, borderLeft: '3px solid #fff', borderRight: '3px solid #fff' }} /></motion.div>
          </motion.div>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8, marginTop: 10 }}>
            {SONGS.slice(1, 5).map((s) => (
              <div key={s.t} style={{ display: 'flex', alignItems: 'center', gap: 8, background: 'rgba(255,255,255,0.05)', borderRadius: 8, overflow: 'hidden' }}><Cover c={s.c} size={34} r={0} /><span style={{ fontFamily: BODY, fontSize: 11, fontWeight: 600, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>{s.t}</span></div>
            ))}
          </div>
        </div>
      </motion.div>
      <div style={{ width: 150, flexShrink: 0 }} className="hidden md:block">
        <div style={muted}>Theme</div>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8, margin: '8px 0 18px' }}>
          {THEMES.map((c) => <div key={c} style={{ width: 24, height: 24, borderRadius: 99, background: c, border: '1px solid rgba(255,255,255,0.2)', outline: c === theme ? '2px solid #fff' : 'none', outlineOffset: 2, transition: 'outline .2s' }} />)}
        </div>
        <div style={muted}>Accent</div>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8, marginTop: 8 }}>
          {ACCENTS.map((c) => <div key={c} style={{ width: 24, height: 24, borderRadius: 99, background: c, outline: c === accent ? '2px solid #fff' : 'none', outlineOffset: 2, transition: 'outline .2s' }} />)}
        </div>
      </div>
    </div>
  )
}

const PERIODS: [string, number, number[]][] = [['Last 7 days', 812, [92, 74, 61, 45, 30]], ['Last 30 days', 3540, [80, 88, 52, 60, 41]], ['This year', 48213, [95, 70, 77, 50, 38]]]
function StatsScene() {
  const p = Math.floor(useTick(100) / 22) % PERIODS.length
  const [label, mins, vals] = PERIODS[p]
  return (
    <div style={{ position: 'absolute', inset: 0, padding: '24px 26px', display: 'flex', flexDirection: 'column', gap: 14 }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
        <div style={{ ...h, fontSize: 20, marginRight: 'auto' }}>Your Top</div>
        {PERIODS.map(([n], i) => (
          <span key={n} style={{ fontFamily: BODY, fontSize: 12, fontWeight: 500, padding: '5px 11px', borderRadius: 99, transition: 'all .3s', background: i === p ? BLUE_DEEP : 'rgba(255,255,255,0.06)', color: i === p ? '#fff' : 'rgba(255,255,255,0.6)' }}>{n}</span>
        ))}
      </div>
      <div style={{ ...panel, padding: '14px 18px', display: 'flex', alignItems: 'baseline', gap: 10 }}>
        <AnimatePresence mode="wait"><motion.span key={p} initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -8 }} style={{ ...h, fontSize: 32 }}>{mins.toLocaleString('en-US')}</motion.span></AnimatePresence>
        <span style={muted}>minutes · {label.toLowerCase()} · kept on your PC</span>
      </div>
      <div style={{ display: 'grid', gap: 9 }}>
        {SONGS.slice(0, 5).map((s, i) => (
          <div key={s.a} style={{ display: 'grid', gridTemplateColumns: '28px 110px 1fr', alignItems: 'center', gap: 10 }}>
            <Cover c={s.c} size={28} r={99} />
            <span style={{ fontFamily: BODY, fontSize: 12.5, fontWeight: 600, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>{s.a}</span>
            <div style={{ height: 8, borderRadius: 99, background: 'rgba(255,255,255,0.06)' }}>
              <motion.div animate={{ width: `${vals[i]}%` }} transition={{ type: 'spring', stiffness: 90, damping: 18 }} style={{ height: '100%', borderRadius: 99, background: `linear-gradient(90deg, ${BLUE_LIGHT}, ${BLUE_DEEP})` }} />
            </div>
          </div>
        ))}
      </div>
      <div style={{ ...muted, marginTop: 'auto' }}>Scrobbling to ListenBrainz and Last.fm: on</div>
    </div>
  )
}

/* ---------- the tour ---------- */
const TOUR = [
  { title: 'Lyrics that sing along', text: 'Each word lights up as it\'s sung, held notes glow and swell, and the background drifts in the cover\'s colours.', nav: 'home', Scene: LyricsScene },
  { title: 'Rustify Shield', text: 'A built-in ad and tracker firewall for every connection the app makes, with a live log and your own rules.', nav: 'shield', Scene: ShieldScene },
  { title: 'No account? No problem', text: 'Free mode plays full songs from Audius, your own lossless files and YouTube through your yt-dlp.', nav: 'search', Scene: FreeScene },
  { title: 'Bring every playlist', text: 'Apple Music, YouTube Music, SoundCloud, Deezer, Amazon Music, Audius, Spotify or any CSV.', nav: 'library', Scene: ImportScene },
  { title: 'Smart playlists', text: 'Set the rules once. "On repeat", "Forgotten favourites" or your own, and they keep themselves up to date.', nav: 'library', Scene: SmartScene },
  { title: 'Rustify Rewind', text: 'Your year as a story, out the same day as Wrapped, and it counts everything you played.', nav: 'top', Scene: RewindScene },
  { title: 'Studio sound', text: 'A 10-band equalizer with presets, karaoke mode, crossfade, volume levelling and a live visualizer.', nav: 'settings', Scene: SoundScene },
  { title: 'Make it yours', text: 'Six dark themes and eight accent colours, plus density, artwork corners and motion.', nav: 'settings', Scene: ThemesScene },
  { title: 'Stats any time', text: 'Top artists, songs and minutes for any period, kept on your PC, with ListenBrainz and Last.fm scrobbling.', nav: 'top', Scene: StatsScene },
]

function AppWindow({ index }: { index: number }) {
  const { Scene, nav } = TOUR[index]
  return (
    <div style={{ borderRadius: 18, overflow: 'hidden', background: '#0e1014', border: '1px solid rgba(255,255,255,0.1)', boxShadow: '0 50px 120px rgba(0,0,0,0.65), 0 0 0 1px rgba(0,0,0,0.4)' }}>
      {/* title bar */}
      <div style={{ height: 34, display: 'flex', alignItems: 'center', gap: 8, padding: '0 12px', background: '#08090c', borderBottom: '1px solid rgba(255,255,255,0.05)' }}>
        <Logo size={15} id="tour-logo" />
        <span style={{ fontFamily: BODY, fontSize: 12, fontWeight: 600 }}>Rustify</span>
        <span className="hidden sm:inline" style={{ ...muted, fontSize: 11, margin: '0 auto' }}>Crystal Horizons · Juniper &amp; Ash</span>
        <span style={{ marginLeft: 'auto', display: 'flex', gap: 14, color: 'rgba(255,255,255,0.5)', fontSize: 11 }} aria-hidden="true">— ▢ ✕</span>
      </div>
      <div style={{ display: 'grid', gridTemplateColumns: '54px 1fr', height: 'clamp(380px, 44vw, 450px)' }}>
        <div style={{ background: '#0a0b0e', borderRight: '1px solid rgba(255,255,255,0.05)', display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 6, paddingTop: 14 }}>
          {['home', 'search', 'library', 'top', 'shield', 'settings'].map((k) => (
            <div key={k} style={{ position: 'relative', width: 36, height: 36, display: 'grid', placeItems: 'center', color: k === nav ? '#fff' : 'rgba(255,255,255,0.38)' }}>
              {k === nav && <motion.div layoutId="tour-nav" transition={{ type: 'spring', stiffness: 420, damping: 34 }} style={{ position: 'absolute', inset: 0, borderRadius: 10, background: 'rgba(79,195,247,0.16)' }} />}
              <span style={{ position: 'relative' }}><Glyph d={ICON[k]} /></span>
            </div>
          ))}
        </div>
        <div style={{ position: 'relative', overflow: 'hidden', background: 'linear-gradient(180deg, #14171c, #0e1014)' }}>
          <AnimatePresence mode="wait">
            <motion.div key={index} initial={{ opacity: 0, y: 18, filter: 'blur(8px)' }} animate={{ opacity: 1, y: 0, filter: 'blur(0px)' }} exit={{ opacity: 0, y: -12, filter: 'blur(6px)' }} transition={{ duration: 0.45, ease }}
              style={{ position: 'absolute', inset: 0 }}>
              <Scene />
            </motion.div>
          </AnimatePresence>
        </div>
      </div>
      {/* player bar */}
      <div style={{ height: 62, display: 'grid', gridTemplateColumns: '1fr auto 1fr', alignItems: 'center', gap: 12, padding: '0 14px', background: '#101318', borderTop: '1px solid rgba(255,255,255,0.06)' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0 }}>
          <Cover c={SONGS[0].c} size={38} r={6} />
          <div className="hidden sm:block" style={{ minWidth: 0 }}><div style={{ fontFamily: BODY, fontSize: 12.5, fontWeight: 600, whiteSpace: 'nowrap' }}>Crystal Horizons</div><div style={{ ...muted, fontSize: 11 }}>Juniper &amp; Ash</div></div>
        </div>
        <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 5 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 16, color: 'rgba(255,255,255,0.7)', fontSize: 12 }} aria-hidden="true">
            <span>⏮</span>
            <div style={{ width: 30, height: 30, borderRadius: 99, background: `linear-gradient(135deg, ${BLUE_LIGHT}, ${BLUE_DEEP})`, display: 'grid', placeItems: 'center' }}><div style={{ width: 8, height: 10, borderLeft: '3px solid #fff', borderRight: '3px solid #fff' }} /></div>
            <span>⏭</span>
          </div>
          <div style={{ width: 'clamp(120px, 26vw, 300px)', height: 3, borderRadius: 9, background: 'rgba(255,255,255,0.12)', overflow: 'hidden' }}><div className="tour-progress" style={{ height: '100%', background: '#fff', borderRadius: 9 }} /></div>
        </div>
        <div style={{ display: 'flex', justifyContent: 'flex-end', alignItems: 'center', gap: 8 }} className="hidden sm:flex">
          <span style={{ ...muted, fontSize: 11 }}>Vol</span>
          <div style={{ width: 70, height: 3, borderRadius: 9, background: 'rgba(255,255,255,0.12)' }}><div style={{ width: '64%', height: '100%', background: '#fff', borderRadius: 9 }} /></div>
          <span style={{ ...muted, fontSize: 11 }}>64</span>
        </div>
      </div>
    </div>
  )
}

export default function FeatureTour() {
  const ref = useRef<HTMLDivElement>(null)
  const inView = useInView(ref, { amount: 0.3 })
  const [index, setIndex] = useState(0)
  const [paused, setPaused] = useState(false)

  // Move on to the next feature by itself, only while the tour is on screen and not hovered.
  useEffect(() => {
    if (!inView || paused) return
    const t = setTimeout(() => setIndex((i) => (i + 1) % TOUR.length), SCENE_MS)
    return () => clearTimeout(t)
  }, [index, inView, paused])

  const running = inView && !paused

  return (
    <div ref={ref} onMouseEnter={() => setPaused(true)} onMouseLeave={() => setPaused(false)}
      className="grid lg:grid-cols-[340px_1fr] items-center" style={{ gap: 36, maxWidth: 1180, margin: '64px auto 0' }}>
      {/* phones: a row of chips */}
      <div className="lg:hidden flex gap-2 overflow-x-auto pb-2" style={{ scrollbarWidth: 'none' }} role="tablist" aria-label="Features">
        {TOUR.map((f, i) => (
          <button key={f.title} role="tab" aria-selected={i === index} onClick={() => setIndex(i)}
            style={{ flexShrink: 0, fontFamily: BODY, fontSize: 13, fontWeight: 600, padding: '9px 14px', borderRadius: 99, border: '1px solid rgba(255,255,255,0.12)', cursor: 'pointer', background: i === index ? `linear-gradient(135deg, ${BLUE_LIGHT}, ${BLUE_DEEP})` : 'rgba(255,255,255,0.04)', color: '#fff' }}>
            {f.title}
          </button>
        ))}
      </div>
      {/* desktop: the list */}
      <div className="hidden lg:grid" style={{ gap: 4 }} role="tablist" aria-label="Features">
        {TOUR.map((f, i) => {
          const active = i === index
          return (
            <button key={f.title} role="tab" aria-selected={active} onClick={() => setIndex(i)}
              style={{ textAlign: 'left', position: 'relative', padding: '14px 18px', borderRadius: 16, border: 'none', cursor: 'pointer', background: active ? 'rgba(255,255,255,0.06)' : 'transparent', color: '#fff', overflow: 'hidden', transition: 'background .3s' }}>
              <div style={{ fontFamily: DISPLAY, fontWeight: 700, fontSize: 19, letterSpacing: '-0.02em', color: active ? '#fff' : 'rgba(255,255,255,0.45)', transition: 'color .3s' }}>{f.title}</div>
              <AnimatePresence initial={false}>
                {active && (
                  <motion.p initial={{ height: 0, opacity: 0 }} animate={{ height: 'auto', opacity: 1 }} exit={{ height: 0, opacity: 0 }} transition={{ duration: 0.4, ease }}
                    style={{ fontFamily: BODY, fontSize: 14, lineHeight: 1.6, color: 'rgba(255,255,255,0.62)', overflow: 'hidden', paddingTop: 6 }}>
                    {f.text}
                  </motion.p>
                )}
              </AnimatePresence>
              {active && (
                <div style={{ position: 'absolute', left: 18, right: 18, bottom: 6, height: 2, borderRadius: 9, background: 'rgba(255,255,255,0.08)', overflow: 'hidden' }}>
                  <motion.div key={`${index}-${running}`} initial={{ width: running ? '0%' : '100%' }} animate={{ width: '100%' }} transition={{ duration: running ? SCENE_MS / 1000 : 0, ease: 'linear' }}
                    style={{ height: '100%', background: `linear-gradient(90deg, ${BLUE_LIGHT}, ${BLUE_DEEP})` }} />
                </div>
              )}
            </button>
          )
        })}
      </div>
      <motion.div initial={{ opacity: 0, y: 50, scale: 0.96 }} whileInView={{ opacity: 1, y: 0, scale: 1 }} viewport={{ once: true, amount: 0.25 }} transition={{ duration: 1, ease }} style={{ position: 'relative' }}>
        <div aria-hidden="true" style={{ position: 'absolute', inset: '-8% -6%', background: 'radial-gradient(ellipse at 50% 55%, rgba(30,107,229,0.35), transparent 65%)', filter: 'blur(40px)' }} />
        <div style={{ position: 'relative' }}><AppWindow index={index} /></div>
        <p className="lg:hidden" style={{ fontFamily: BODY, fontSize: 14, lineHeight: 1.6, color: 'rgba(255,255,255,0.65)', marginTop: 18, textAlign: 'center' }}>{TOUR[index].text}</p>
      </motion.div>
    </div>
  )
}

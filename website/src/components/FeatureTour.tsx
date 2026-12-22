import { useEffect, useRef, useState } from 'react'
import { AnimatePresence, motion, useInView } from 'framer-motion'
import { BLUE_DEEP, BLUE_LIGHT, BODY, DISPLAY, VERSION } from '../brand'

const ease = [0.22, 1, 0.36, 1] as const

// Each clip is a real screen recording of the Rustify app (public/tour/<key>.mp4).
const TOUR = [
  { key: 'lyrics', focus: '78% 50%', title: 'Lyrics that sing along', text: 'Full-screen lyrics: each word lights up as it\'s sung, the current line glides into place, and the background is painted from the cover.' },
  { key: 'shield', focus: '45% 30%', title: 'Rustify Shield', text: 'Every connection Rustify makes passes through Shield, with live counters, protection switches and your own block list. Rustify loads no ads or trackers, and Shield proves it.' },
  { key: 'free', focus: '45% 30%', title: 'No account? No problem', text: 'Free mode searches Audius and, with your own yt-dlp, YouTube, then plays the full song. No Spotify account needed.' },
  { key: 'import', focus: '45% 50%', title: 'Bring every playlist', text: 'Paste a link from Deezer, Spotify, Apple Music, YouTube Music, SoundCloud, Amazon Music or Audius, or drop a CSV. It becomes a playlist.' },
  { key: 'smart', focus: '45% 50%', title: 'Smart playlists', text: 'Start from a template like "On repeat" or "Forgotten favourites", or set your own rules. The playlist fills itself and keeps up as you listen.' },
  { key: 'rewind', focus: '50% 50%', title: 'Rustify Rewind', text: 'Your year as a story: minutes, top genres, artists, songs and more. Out the same day as Wrapped, counting everything you played.' },
  { key: 'sound', focus: '38% 35%', title: 'Studio sound', text: 'A 10-band equalizer with presets, volume levelling, crossfade, karaoke and a live visualizer for everything Rustify plays itself.' },
  { key: 'themes', focus: '38% 40%', title: 'Make it yours', text: 'Six dark themes, eight accents, and your own: pick every colour and share it as a code. Or let the whole app follow the album cover.' },
  { key: 'stats', focus: '42% 35%', title: 'Stats any time', text: 'Minutes, plays, top songs and top artists for the last week, month, year or all time, kept only on your PC.' },
]

function usePhone() {
  const q = '(max-width: 1023px)'
  const [phone, setPhone] = useState(() => typeof window !== 'undefined' && window.matchMedia(q).matches)
  useEffect(() => {
    const m = window.matchMedia(q)
    const on = () => setPhone(m.matches)
    m.addEventListener('change', on)
    return () => m.removeEventListener('change', on)
  }, [])
  return phone
}

export default function FeatureTour() {
  const ref = useRef<HTMLDivElement>(null)
  const video = useRef<HTMLVideoElement>(null)
  const bar = useRef<HTMLDivElement>(null)
  const inView = useInView(ref, { amount: 0.3 })
  const [index, setIndex] = useState(0)
  const [paused, setPaused] = useState(false)
  const phone = usePhone()

  // Play only while the tour is on screen.
  useEffect(() => {
    const v = video.current
    if (!v) return
    if (inView) v.play().catch(() => {})
    else v.pause()
  }, [inView, index])

  // The progress line follows the clip itself.
  useEffect(() => {
    let raf = 0
    const tick = () => {
      const v = video.current
      if (v && bar.current && v.duration) bar.current.style.width = `${(v.currentTime / v.duration) * 100}%`
      raf = requestAnimationFrame(tick)
    }
    if (inView) raf = requestAnimationFrame(tick)
    return () => cancelAnimationFrame(raf)
  }, [inView, index])

  const next = () => {
    if (paused) { video.current?.play(); return } // hovering: replay the same feature
    setIndex((i) => (i + 1) % TOUR.length)
  }
  const f = TOUR[index]

  return (
    <div ref={ref} onMouseEnter={() => setPaused(true)} onMouseLeave={() => setPaused(false)}
      className="grid lg:grid-cols-[330px_1fr] items-center" style={{ gap: 36, maxWidth: 1240, margin: '64px auto 0' }}>
      {/* phones: a row of chips */}
      <div className="lg:hidden flex gap-2 overflow-x-auto pb-2" style={{ scrollbarWidth: 'none' }} role="tablist" aria-label="Features">
        {TOUR.map((t, i) => (
          <button key={t.key} role="tab" aria-selected={i === index} onClick={() => setIndex(i)}
            style={{ flexShrink: 0, fontFamily: BODY, fontSize: 13, fontWeight: 600, padding: '9px 14px', borderRadius: 99, border: '1px solid rgba(255,255,255,0.12)', cursor: 'pointer', background: i === index ? `linear-gradient(135deg, ${BLUE_LIGHT}, ${BLUE_DEEP})` : 'rgba(255,255,255,0.04)', color: '#fff' }}>
            {t.title}
          </button>
        ))}
      </div>
      {/* desktop: the list */}
      <div className="hidden lg:grid" style={{ gap: 4 }} role="tablist" aria-label="Features">
        {TOUR.map((t, i) => {
          const active = i === index
          return (
            <button key={t.key} role="tab" aria-selected={active} onClick={() => setIndex(i)}
              style={{ textAlign: 'left', position: 'relative', padding: '14px 18px', borderRadius: 16, border: 'none', cursor: 'pointer', background: active ? 'rgba(255,255,255,0.06)' : 'transparent', color: '#fff', overflow: 'hidden', transition: 'background .3s' }}>
              <div style={{ fontFamily: DISPLAY, fontWeight: 700, fontSize: 19, letterSpacing: '-0.02em', color: active ? '#fff' : 'rgba(255,255,255,0.45)', transition: 'color .3s' }}>{t.title}</div>
              <AnimatePresence initial={false}>
                {active && (
                  <motion.p initial={{ height: 0, opacity: 0 }} animate={{ height: 'auto', opacity: 1 }} exit={{ height: 0, opacity: 0 }} transition={{ duration: 0.4, ease }}
                    style={{ fontFamily: BODY, fontSize: 14, lineHeight: 1.6, color: 'rgba(255,255,255,0.62)', overflow: 'hidden', paddingTop: 6 }}>
                    {t.text}
                  </motion.p>
                )}
              </AnimatePresence>
              {active && (
                <div style={{ position: 'absolute', left: 18, right: 18, bottom: 6, height: 2, borderRadius: 9, background: 'rgba(255,255,255,0.08)', overflow: 'hidden' }}>
                  <div ref={bar} style={{ height: '100%', width: 0, background: `linear-gradient(90deg, ${BLUE_LIGHT}, ${BLUE_DEEP})` }} />
                </div>
              )}
            </button>
          )
        })}
      </div>

      <motion.div initial={{ opacity: 0, y: 50, scale: 0.96 }} whileInView={{ opacity: 1, y: 0, scale: 1 }} viewport={{ once: true, amount: 0.25 }} transition={{ duration: 1, ease }} style={{ position: 'relative' }}>
        <div aria-hidden="true" style={{ position: 'absolute', inset: '-8% -6%', background: 'radial-gradient(ellipse at 50% 55%, rgba(30,107,229,0.35), transparent 65%)', filter: 'blur(40px)' }} />
        <div style={{ position: 'relative', borderRadius: 14, overflow: 'hidden', border: '1px solid rgba(255,255,255,0.12)', boxShadow: '0 50px 120px rgba(0,0,0,0.65)', background: '#0e1014', aspectRatio: phone ? '5 / 6' : '1400 / 860' }}>
          <AnimatePresence initial={false}>
            <motion.video
              key={f.key}
              ref={(el) => { if (el) video.current = el }}
              poster={`/tour/${f.key}.webp`}
              muted playsInline autoPlay={inView} preload="auto"
              onEnded={next}
              aria-label={`Rustify app recording: ${f.title}`}
              initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.45 }}
              style={{ position: 'absolute', inset: 0, width: '100%', height: '100%', objectFit: 'cover', objectPosition: phone ? f.focus : '50% 50%', display: 'block' }}
            >
              <source src={`/tour/${f.key}.webm`} type="video/webm" />
              <source src={`/tour/${f.key}.mp4`} type="video/mp4" />
            </motion.video>
          </AnimatePresence>
        </div>
        <p className="lg:hidden" style={{ fontFamily: BODY, fontSize: 14, lineHeight: 1.6, color: 'rgba(255,255,255,0.65)', marginTop: 18, textAlign: 'center' }}>{f.text}</p>
        <p style={{ fontFamily: BODY, fontSize: 11.5, color: 'rgba(255,255,255,0.38)', marginTop: 14, textAlign: 'center' }}>
          Recorded straight from Rustify {VERSION}, with a demo library.
        </p>
      </motion.div>
      {/* fetch the next clip early so switching is instant */}
      <link rel="prefetch" href={`/tour/${TOUR[(index + 1) % TOUR.length].key}.webm`} />
    </div>
  )
}

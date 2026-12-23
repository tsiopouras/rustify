import { useEffect, useState } from 'react'
import { motion } from 'framer-motion'
import { APK_SIZE, APK_URL, BLUE_DEEP, BLUE_LIGHT, BODY, DISPLAY, DOWNLOAD_URL, EXE_SIZE, LINUX_SIZE, LINUX_URL, MAC_URL, VERSION } from '../brand'

type Platform = 'windows' | 'macos' | 'linux' | 'android'

const ALL: Platform[] = ['windows', 'macos', 'linux', 'android']

/** Every platform, the visitor's own first. */
function ordered(mine: Platform | null): Platform[] {
  return mine ? [mine, ...ALL.filter((p) => p !== mine)] : ALL
}

/** The visitor's platform, to point them at the right download. */
function usePlatform(): Platform | null {
  const [p, setP] = useState<Platform | null>(null)
  useEffect(() => {
    const ua = navigator.userAgent
    setP(/Android/i.test(ua) ? 'android' : /Windows/i.test(ua) ? 'windows' : /Mac OS X|Macintosh/i.test(ua) ? 'macos' : /Linux|X11/i.test(ua) ? 'linux' : null)
  }, [])
  return p
}

export function WindowsIcon({ size = 22 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
      <defs>
        <linearGradient id="win-g" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor={BLUE_LIGHT} />
          <stop offset="1" stopColor={BLUE_DEEP} />
        </linearGradient>
      </defs>
      <g fill="url(#win-g)">
        <rect x="2" y="2" width="9.4" height="9.4" rx="1.2" />
        <rect x="12.6" y="2" width="9.4" height="9.4" rx="1.2" />
        <rect x="2" y="12.6" width="9.4" height="9.4" rx="1.2" />
        <rect x="12.6" y="12.6" width="9.4" height="9.4" rx="1.2" />
      </g>
    </svg>
  )
}

/** The Android robot (free to use and recolour), in Rustify blue rather than green. */
export function AndroidIcon({ size = 22 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
      <defs>
        <linearGradient id="droid-g" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor={BLUE_LIGHT} />
          <stop offset="1" stopColor={BLUE_DEEP} />
        </linearGradient>
      </defs>
      <g fill="url(#droid-g)">
        {/* antennae */}
        <path d="M7.6 2.6 9.3 5.4M16.4 2.6 14.7 5.4" stroke="url(#droid-g)" strokeWidth="1.2" strokeLinecap="round" />
        {/* head */}
        <path d="M5.4 10.2a6.6 6.6 0 0 1 13.2 0z" />
        {/* body */}
        <path d="M5.4 11.2h13.2v7.2a1.6 1.6 0 0 1-1.6 1.6H7a1.6 1.6 0 0 1-1.6-1.6z" />
        {/* arms and legs */}
        <rect x="2.4" y="11.2" width="2.2" height="6.2" rx="1.1" />
        <rect x="19.4" y="11.2" width="2.2" height="6.2" rx="1.1" />
        <rect x="8" y="19" width="2.4" height="3.6" rx="1.2" />
        <rect x="13.6" y="19" width="2.4" height="3.6" rx="1.2" />
      </g>
      <circle cx="9.3" cy="7.8" r="0.85" fill="#061226" />
      <circle cx="14.7" cy="7.8" r="0.85" fill="#061226" />
    </svg>
  )
}

/** A laptop with a rounded screen: Rustify's sign for the Mac version. */
export function MacIcon({ size = 22 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <defs>
        <linearGradient id="mac-g" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor={BLUE_LIGHT} />
          <stop offset="1" stopColor={BLUE_DEEP} />
        </linearGradient>
      </defs>
      <rect x="3.5" y="4" width="17" height="11.5" rx="2" fill="url(#mac-g)" />
      <rect x="5.3" y="5.8" width="13.4" height="7.9" rx="0.9" fill="#061226" />
      <path d="M1.5 17.5h21l-1.4 2.2a1.6 1.6 0 0 1-1.4.8H4.3a1.6 1.6 0 0 1-1.4-.8z" fill="url(#mac-g)" />
      <rect x="10" y="17.5" width="4" height="1" rx="0.5" fill="#061226" />
    </svg>
  )
}

/** A friendly penguin (Rustify's own drawing) for the Linux version. */
export function LinuxIcon({ size = 22 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
      <defs>
        <linearGradient id="tux-g" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor={BLUE_LIGHT} />
          <stop offset="1" stopColor={BLUE_DEEP} />
        </linearGradient>
      </defs>
      <path d="M12 1.8c-3.1 0-4.9 2.6-4.9 6 0 1.4-.6 2.6-1.5 3.9C4.4 13.4 3.6 15.4 3.6 17.5c0 2.6 3.6 4.7 8.4 4.7s8.4-2.1 8.4-4.7c0-2.1-.8-4.1-2-5.8-.9-1.3-1.5-2.5-1.5-3.9 0-3.4-1.8-6-4.9-6z" fill="url(#tux-g)" />
      <ellipse cx="12" cy="15.6" rx="4.6" ry="5.3" fill="#e8f4ff" />
      <circle cx="10.2" cy="7.4" r="1.15" fill="#e8f4ff" /><circle cx="13.8" cy="7.4" r="1.15" fill="#e8f4ff" />
      <circle cx="10.4" cy="7.6" r="0.55" fill="#061226" /><circle cx="13.6" cy="7.6" r="0.55" fill="#061226" />
      <path d="M10.4 9.6h3.2L12 11.2z" fill="#f6b23c" />
      <path d="M5.6 21.2c.5-1.1 1.9-1.5 3.3-1.2l.4 1.8c-1.3.6-2.9.4-3.7-.6zM18.4 21.2c-.5-1.1-1.9-1.5-3.3-1.2l-.4 1.8c1.3.6 2.9.4 3.7-.6z" fill="#f6b23c" />
    </svg>
  )
}

function Arrow({ size = 16 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path d="M12 4v13M6.5 11.5 12 17l5.5-5.5M5 20.5h14" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  )
}

const PLATFORMS = {
  macos: { name: 'macOS', url: MAC_URL, size: 'Universal', req: 'macOS 11+ · Apple Silicon & Intel', Icon: MacIcon, points: ['One app for Apple Silicon and Intel Macs', 'Sharp on Retina displays, media keys work', 'Free mode and your own files play in Rustify'] },
  linux: { name: 'Linux', url: LINUX_URL, size: LINUX_SIZE, req: 'x86-64 · glibc 2.30+ · X11 & Wayland', Icon: LinuxIcon, points: ['Ubuntu 20.04+, Debian 11+, Fedora, Arch…', 'One-step installer adds it to your app menu', 'Free mode and your own files play in Rustify'] },
  windows: { name: 'Windows', url: DOWNLOAD_URL, size: EXE_SIZE, req: 'Windows 10 & 11 · 64-bit', Icon: WindowsIcon, points: ['Plays Spotify right inside Rustify', 'Media keys, lock screen and taskbar controls', 'One file, no installer'] },
  android: { name: 'Android', url: APK_URL, size: APK_SIZE, req: 'Android 8.0+ · 64-bit', Icon: AndroidIcon, points: ['Phone layout with full-screen lyrics', 'Drives the Spotify app, or plays Free mode itself', 'YouTube songs streamed from your PC', 'Your stats, Rewind and Shield in your pocket'] },
}

/** A light streak that sweeps across a button while it's hovered. */
function Shine({ on }: { on: boolean }) {
  return (
    <motion.span
      aria-hidden="true"
      initial={false}
      animate={on ? { x: ['-120%', '220%'] } : { x: '-120%' }}
      transition={on ? { duration: 0.9, ease: 'easeInOut' } : { duration: 0 }}
      style={{ position: 'absolute', top: 0, bottom: 0, width: '40%', background: 'linear-gradient(100deg, transparent, rgba(255,255,255,0.28), transparent)', pointerEvents: 'none' }}
    />
  )
}

/** Hero: a big button for the visitor's platform, and the others underneath. */
export function HeroDownloads() {
  const mine = usePlatform() ?? 'windows'
  const others = ALL.filter((p) => p !== mine)
  return (
    <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 14 }}>
      <HeroButton k={mine} mine />
      <div style={{ display: 'flex', flexWrap: 'wrap', justifyContent: 'center', alignItems: 'center', gap: '6px 16px', fontFamily: BODY, fontSize: 13, color: 'rgba(255,255,255,0.55)' }}>
        <span>Also for</span>
        {others.map((k) => {
          const P = PLATFORMS[k]
          return (
            <motion.a key={k} href={P.url} download whileHover={{ y: -2, color: '#fff' }} style={{ display: 'inline-flex', alignItems: 'center', gap: 6, color: 'rgba(255,255,255,0.8)', textDecoration: 'none' }}>
              <P.Icon size={16} /> {P.name}
            </motion.a>
          )
        })}
      </div>
    </div>
  )
}

function HeroButton({ k, mine }: { k: Platform; mine: boolean }) {
  const p = PLATFORMS[k]
  const [hover, setHover] = useState(false)
  return (
    <motion.a
      href={p.url}
      download
      onHoverStart={() => setHover(true)}
      onHoverEnd={() => setHover(false)}
      whileHover={{ y: -3 }}
      whileTap={{ scale: 0.97 }}
      aria-label={`Download Rustify for ${p.name} (${p.size})`}
      style={{
        position: 'relative', overflow: 'hidden', display: 'flex', alignItems: 'center', gap: 14, minWidth: 210,
        padding: '12px 22px 12px 12px', borderRadius: 20, textDecoration: 'none', color: '#fff',
        background: mine ? 'linear-gradient(135deg, rgba(79,195,247,0.22), rgba(30,107,229,0.18))' : 'rgba(255,255,255,0.06)',
        border: `1px solid ${hover || mine ? 'rgba(79,195,247,0.65)' : 'rgba(255,255,255,0.18)'}`,
        boxShadow: hover ? '0 0 0 4px rgba(79,195,247,0.12), 0 18px 50px rgba(30,107,229,0.45)' : '0 12px 40px rgba(0,0,0,0.35)',
        backdropFilter: 'blur(16px)', WebkitBackdropFilter: 'blur(16px)', transition: 'border-color .25s, box-shadow .25s',
      }}
    >
      <Shine on={hover} />
      <span style={{ display: 'grid', placeItems: 'center', width: 46, height: 46, borderRadius: 14, background: 'rgba(4,10,24,0.75)', border: '1px solid rgba(79,195,247,0.35)', boxShadow: 'inset 0 1px 0 rgba(255,255,255,0.08)' }}>
        <motion.span animate={hover ? { rotate: [0, -8, 8, 0], scale: [1, 1.12, 1] } : {}} transition={{ duration: 0.5 }} style={{ display: 'flex' }}>
          <p.Icon size={24} />
        </motion.span>
      </span>
      <span style={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-start', lineHeight: 1.1 }}>
        <span style={{ fontFamily: BODY, fontSize: 10.5, letterSpacing: '0.18em', textTransform: 'uppercase', color: 'rgba(255,255,255,0.6)' }}>Download for</span>
        <span style={{ fontFamily: DISPLAY, fontSize: 22, fontWeight: 700, letterSpacing: '-0.02em', marginTop: 3 }}>{p.name}</span>
      </span>
      <motion.span animate={{ y: hover ? [0, 4, 0] : 0 }} transition={hover ? { duration: 0.8, repeat: Infinity } : { duration: 0.2 }} style={{ marginLeft: 'auto', display: 'flex', color: hover ? BLUE_LIGHT : 'rgba(255,255,255,0.7)' }}>
        <Arrow />
      </motion.span>
    </motion.a>
  )
}

/** Download section: a card per platform. */
export function DownloadCards() {
  const mine = usePlatform()
  return (
    <div className="grid sm:grid-cols-2" style={{ gap: 22, maxWidth: 880, margin: '44px auto 0', textAlign: 'left' }}>
      {ordered(mine).map((k, i) => <Card key={k} k={k} mine={mine === k} delay={i * 0.12} />)}
    </div>
  )
}

function Card({ k, mine, delay }: { k: Platform; mine: boolean; delay: number }) {
  const p = PLATFORMS[k]
  const [hover, setHover] = useState(false)
  const lit = hover || mine
  return (
    <motion.div
      initial={{ opacity: 0, y: 40 }} whileInView={{ opacity: 1, y: 0 }} viewport={{ once: true, amount: 0.3 }}
      transition={{ duration: 0.8, delay, ease: [0.22, 1, 0.36, 1] }}
      onHoverStart={() => setHover(true)} onHoverEnd={() => setHover(false)}
      style={{ position: 'relative', borderRadius: 28, padding: 1.5, overflow: 'hidden' }}
    >
      {/* A slowly turning ring of light around the card (always on for the visitor's own device). */}
      <motion.div
        aria-hidden="true"
        animate={{ rotate: 360 }}
        transition={{ duration: 8, repeat: Infinity, ease: 'linear' }}
        style={{ position: 'absolute', inset: '-60%', background: `conic-gradient(from 0deg, transparent 0deg, ${BLUE_LIGHT} 60deg, ${BLUE_DEEP} 120deg, transparent 180deg, transparent 360deg)`, opacity: lit ? 0.95 : 0.18, transition: 'opacity .4s' }}
      />
      <div style={{ position: 'relative', borderRadius: 27, padding: '30px 28px 28px', background: 'linear-gradient(180deg, rgba(10,16,32,0.96), rgba(5,8,18,0.98))', height: '100%', display: 'flex', flexDirection: 'column' }}>
        {mine && (
          <span style={{ position: 'absolute', top: 18, right: 18, fontFamily: BODY, fontSize: 10.5, fontWeight: 600, letterSpacing: '0.14em', textTransform: 'uppercase', padding: '5px 10px', borderRadius: 99, color: '#e0f2fe', background: 'rgba(79,195,247,0.16)', border: '1px solid rgba(79,195,247,0.4)' }}>
            For your device
          </span>
        )}
        <div style={{ position: 'relative', width: 84, height: 84 }}>
          <motion.div aria-hidden="true" animate={{ scale: [1, 1.15, 1], opacity: [0.55, 0.85, 0.55] }} transition={{ duration: 3.2, repeat: Infinity, ease: 'easeInOut' }}
            style={{ position: 'absolute', inset: -18, borderRadius: '50%', background: 'radial-gradient(circle, rgba(79,195,247,0.45), transparent 65%)' }} />
          <motion.div animate={{ y: [0, -6, 0] }} transition={{ duration: 3.2, repeat: Infinity, ease: 'easeInOut' }}
            style={{ position: 'relative', width: 84, height: 84, borderRadius: 24, display: 'grid', placeItems: 'center', background: 'linear-gradient(160deg, rgba(20,32,60,0.95), rgba(6,12,26,0.95))', border: '1px solid rgba(79,195,247,0.35)', boxShadow: '0 16px 40px rgba(0,0,0,0.5), inset 0 1px 0 rgba(255,255,255,0.08)' }}>
            <p.Icon size={44} />
          </motion.div>
        </div>
        <div style={{ fontFamily: DISPLAY, fontSize: 32, fontWeight: 800, letterSpacing: '-0.03em', marginTop: 22 }}>{p.name}</div>
        <div style={{ fontFamily: BODY, fontSize: 13, color: 'rgba(255,255,255,0.55)', marginTop: 4 }}>{p.req} · v{VERSION}</div>
        <ul style={{ listStyle: 'none', margin: '18px 0 24px', padding: 0, display: 'grid', gap: 9 }}>
          {p.points.map((t) => (
            <li key={t} style={{ display: 'flex', gap: 10, alignItems: 'flex-start', fontFamily: BODY, fontSize: 14, lineHeight: 1.45, color: 'rgba(255,255,255,0.78)' }}>
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" style={{ flexShrink: 0, marginTop: 2 }} aria-hidden="true"><path d="M5 12.5l4.2 4.2L19 7" stroke={BLUE_LIGHT} strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" /></svg>
              {t}
            </li>
          ))}
        </ul>
        <motion.a
          href={p.url}
          download
          whileHover={{ scale: 1.03 }}
          whileTap={{ scale: 0.97 }}
          aria-label={`Download Rustify for ${p.name} (${p.size})`}
          style={{ position: 'relative', overflow: 'hidden', marginTop: 'auto', display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 10, padding: '16px 22px', borderRadius: 16, textDecoration: 'none', color: '#fff', fontFamily: BODY, fontSize: 15, fontWeight: 600, background: `linear-gradient(135deg, ${BLUE_LIGHT}, ${BLUE_DEEP})`, boxShadow: hover ? '0 14px 44px rgba(30,107,229,0.6)' : '0 10px 30px rgba(30,107,229,0.35)', transition: 'box-shadow .25s' }}
        >
          <Shine on={hover} />
          <motion.span animate={{ y: hover ? [0, 3, 0] : 0 }} transition={hover ? { duration: 0.8, repeat: Infinity } : { duration: 0.2 }} style={{ display: 'flex' }}><Arrow size={18} /></motion.span>
          Download for {p.name}
          <span style={{ fontWeight: 500, opacity: 0.8 }}>· {p.size}</span>
        </motion.a>
      </div>
    </motion.div>
  )
}

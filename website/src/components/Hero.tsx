import { useRef } from 'react'
import { motion, useScroll, useTransform } from 'framer-motion'
import Logo from './Logo'
import { APK_URL, BLUE_DEEP, BLUE_LIGHT, BODY, DISPLAY, DOWNLOAD_URL, GITHUB_URL, VERSION } from '../brand'

const label: React.CSSProperties = {
  fontSize: '10.5px', fontWeight: 500, letterSpacing: '0.16em', textTransform: 'uppercase',
  color: 'rgba(255,255,255,0.6)', fontFamily: BODY, textDecoration: 'none',
}

const GITHUB_PATH = 'M12 .3a12 12 0 00-3.8 23.4c.6.1.8-.3.8-.6v-2c-3.3.7-4-1.6-4-1.6-.6-1.4-1.4-1.8-1.4-1.8-1-.7.1-.7.1-.7 1.2 0 1.9 1.2 1.9 1.2 1 1.8 2.8 1.3 3.5 1 0-.8.4-1.3.7-1.6-2.7-.3-5.5-1.3-5.5-6 0-1.2.5-2.3 1.3-3.1-.2-.4-.6-1.6 0-3.2 0 0 1-.3 3.4 1.2a11.5 11.5 0 016 0C17.3 4.7 18.3 5 18.3 5c.7 1.6.2 2.8.1 3.2.8.8 1.3 1.9 1.3 3.2 0 4.6-2.8 5.6-5.5 5.9.4.4.8 1.1.8 2.2v3.3c0 .3.2.7.8.6A12 12 0 0012 .3'

function Social({ path, href, name }: { path: string; href: string; name: string }) {
  return (
    <a href={href} target="_blank" rel="noreferrer" aria-label={name} style={{ display: 'flex' }}>
      <svg width="15" height="15" viewBox="0 0 24 24" fill="rgba(255,255,255,0.7)" xmlns="http://www.w3.org/2000/svg">
        <path d={path} />
      </svg>
    </a>
  )
}

// Our stand-in for the hero video: the app's moving cover-colour backdrop, in brand blue,
// with five soft light pillars shaped like the logo's sound bars.
export function Aurora({ dim = 1 }: { dim?: number }) {
  const blobs = [
    { color: `rgba(30,107,229,${0.55 * dim})`, size: 900, style: { left: '-18%', top: '-30%' }, x: [0, 120, -40, 0], y: [0, 80, 140, 0], d: 26 },
    { color: `rgba(79,195,247,${0.38 * dim})`, size: 720, style: { right: '-14%', top: '-8%' }, x: [0, -140, -60, 0], y: [0, 120, -40, 0], d: 30 },
    { color: `rgba(88,70,230,${0.34 * dim})`, size: 820, style: { left: '24%', bottom: '-46%' }, x: [0, 90, -110, 0], y: [0, -90, -30, 0], d: 34 },
  ]
  const pillars = [0.42, 0.72, 1, 0.72, 0.42]
  return (
    <div aria-hidden="true" style={{ position: 'absolute', inset: 0, overflow: 'hidden', background: 'radial-gradient(ellipse at 50% 40%, #0a1530 0%, #04060d 70%)' }}>
      {blobs.map((b, i) => (
        <motion.div
          key={i}
          animate={{ x: b.x, y: b.y, scale: [1, 1.12, 0.94, 1] }}
          transition={{ duration: b.d, repeat: Infinity, ease: 'easeInOut' }}
          style={{ position: 'absolute', width: b.size, height: b.size, borderRadius: '50%', background: `radial-gradient(circle, ${b.color} 0%, transparent 65%)`, filter: 'blur(30px)', ...b.style }}
        />
      ))}
      <div style={{ position: 'absolute', inset: 0, display: 'flex', alignItems: 'center', justifyContent: 'center', gap: '3.4vw' }}>
        {pillars.map((h, i) => (
          <motion.div
            key={i}
            animate={{ scaleY: [h, h * 1.22, h * 0.82, h] }}
            transition={{ duration: 5.5 + i * 0.7, repeat: Infinity, ease: 'easeInOut', delay: i * 0.35 }}
            style={{ width: '7.5vw', height: '78vh', borderRadius: '999px', opacity: 0.9 * dim, background: 'linear-gradient(to bottom, rgba(79,195,247,0) 0%, rgba(79,195,247,0.34) 35%, rgba(30,107,229,0.4) 65%, rgba(30,107,229,0) 100%)', filter: 'blur(22px)' }}
          />
        ))}
      </div>
    </div>
  )
}

export default function Hero() {
  const ref = useRef<HTMLElement>(null)
  const { scrollYProgress } = useScroll({ target: ref, offset: ['start start', 'end start'] })
  const contentY = useTransform(scrollYProgress, [0, 1], [0, -140])
  const contentOpacity = useTransform(scrollYProgress, [0, 0.7], [1, 0])
  const bgScale = useTransform(scrollYProgress, [0, 1], [1, 1.18])

  return (
    <section id="top" ref={ref} style={{ position: 'relative', width: '100%', height: '100vh', minHeight: '620px', overflow: 'hidden' }}>
      <motion.div style={{ position: 'absolute', inset: 0, scale: bgScale }}>
        <Aurora />
      </motion.div>
      {/* Overlays */}
      <div style={{ position: 'absolute', inset: 0, background: 'rgba(0,0,0,0.20)' }} />
      <div style={{ position: 'absolute', inset: 0, background: 'linear-gradient(to bottom, rgba(0,0,0,0.26) 0%, transparent 22%, transparent 60%, rgba(0,0,0,0.38) 100%)' }} />
      <div style={{ position: 'absolute', inset: 0, background: 'linear-gradient(to right, rgba(0,0,0,0.15) 0%, transparent 18%, transparent 82%, rgba(0,0,0,0.15) 100%)' }} />
      <div style={{ position: 'absolute', top: '-14%', left: '50%', transform: 'translateX(-50%)', width: '1000px', height: '720px', background: 'radial-gradient(ellipse at 50% 30%, rgba(79,195,247,0.08) 0%, transparent 68%)', pointerEvents: 'none' }} />

      {/* Centered lockup */}
      <motion.div style={{ position: 'relative', zIndex: 10, height: '100%', display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center', textAlign: 'center', padding: '0 24px', y: contentY, opacity: contentOpacity }}>
        {/* Brand */}
        <motion.div
          initial={{ opacity: 0, y: 12 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.7, delay: 0.1, ease: 'easeOut' }}
          style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: '10px', marginBottom: '26px' }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: '10px' }}>
            <Logo size={22} id="hero-logo" />
            <span style={{ fontSize: '15px', fontWeight: 500, letterSpacing: '0.28em', textTransform: 'uppercase', color: '#fff', fontFamily: BODY, paddingLeft: '0.28em' }}>Rustify</span>
          </div>
          <span style={{ fontSize: '10px', fontWeight: 500, letterSpacing: '0.34em', textTransform: 'uppercase', color: 'rgba(255,255,255,0.65)', fontFamily: BODY, paddingLeft: '0.34em' }}>Presents</span>
        </motion.div>

        {/* Headline */}
        <motion.h1
          initial={{ opacity: 0, y: 24 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.85, delay: 0.24, ease: 'easeOut' }}
          style={{ margin: 0, fontFamily: DISPLAY, color: '#fff', letterSpacing: '-0.045em' }}
        >
          <span style={{ display: 'block', fontWeight: 300, fontSize: 'clamp(3.6rem, 10vw, 7.6rem)', lineHeight: 0.95, textShadow: '0 2px 40px rgba(0,0,0,0.4)' }}>Music,</span>
          <span style={{ display: 'block', fontWeight: 800, fontSize: 'clamp(3.6rem, 10vw, 7.6rem)', lineHeight: 0.95, paddingBottom: '0.08em', background: `linear-gradient(100deg, #fff 20%, ${BLUE_LIGHT} 62%, ${BLUE_DEEP} 100%)`, WebkitBackgroundClip: 'text', backgroundClip: 'text', color: 'transparent' }}>refined.</span>
        </motion.h1>

        {/* Subtext */}
        <motion.p
          initial={{ opacity: 0, y: 18 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.8, delay: 0.42, ease: 'easeOut' }}
          style={{ margin: '24px 0 0', maxWidth: '520px', fontFamily: BODY, fontWeight: 400, fontSize: '17px', lineHeight: 1.6, color: 'rgba(255,255,255,0.78)', textShadow: '0 1px 20px rgba(0,0,0,0.45)' }}
        >
          Your Spotify library in a native Rust player. Ten times lighter on memory, with lyrics that move like the music.
        </motion.p>

        {/* Oval buttons — true ellipses via border-radius: 50% */}
        <motion.div
          initial={{ opacity: 0, y: 18 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.8, delay: 0.58, ease: 'easeOut' }}
          style={{ marginTop: '38px', display: 'flex', flexWrap: 'wrap', justifyContent: 'center', gap: '14px' }}
        >
          {[{ href: DOWNLOAD_URL, text: 'Windows' }, { href: APK_URL, text: 'Android' }].map((b) => (
            <motion.a
              key={b.text}
              href={b.href}
              download
              whileHover={{ backgroundColor: 'rgba(255,255,255,0.12)' }}
              whileTap={{ scale: 0.97 }}
              style={{ padding: '20px 52px', borderRadius: '50%', border: '1px solid rgba(255,255,255,0.6)', color: '#fff', textDecoration: 'none', fontSize: '12px', fontWeight: 500, letterSpacing: '0.22em', textTransform: 'uppercase', fontFamily: BODY, backgroundColor: 'rgba(255,255,255,0)' }}
            >
              {b.text}
            </motion.a>
          ))}
        </motion.div>
        <motion.span
          initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ duration: 0.8, delay: 0.72 }}
          style={{ ...label, marginTop: '16px', fontSize: '10px', color: 'rgba(255,255,255,0.5)' }}
        >
          v{VERSION} · Windows 10 &amp; 11 · Android 8+ · Free
        </motion.span>
      </motion.div>

      {/* Footer bar */}
      <motion.div
        className="hidden md:flex"
        initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ duration: 0.8, delay: 0.8, ease: 'easeOut' }}
        style={{ position: 'absolute', bottom: 0, left: 0, right: 0, zIndex: 10, alignItems: 'center', justifyContent: 'space-between', padding: '0 clamp(18px, 4vw, 40px) 26px', gap: '16px' }}
      >
        {/* Left */}
        <div style={{ display: 'flex', alignItems: 'center', gap: '20px' }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: '14px' }}>
            <Social path={GITHUB_PATH} href={GITHUB_URL} name="Rustify on GitHub" />
          </div>
          <a href="#privacy" style={label}>Privacy Policy</a>
        </div>

        {/* Center */}
        <div className="hidden md:flex" style={{ position: 'absolute', left: '50%', transform: 'translateX(-50%)', ...label, gap: '5px' }}>
          <span style={{ color: 'rgba(255,255,255,0.9)', fontWeight: 600 }}>Scroll</span>
          <span>To Navigate</span>
        </div>

        {/* Right */}
        <div style={{ display: 'flex', alignItems: 'center', gap: '18px' }}>
          <a href="#terms" style={label}>Terms of Service</a>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg" style={{ opacity: 0.7 }} aria-hidden="true">
            {[5, 10, 15, 20].map((x, i) => (
              <path key={x} className="eq-bar" style={{ animationDelay: `${i * 0.18}s` }} d={`M${x} 19V5`} stroke="#fff" strokeWidth="1.6" strokeLinecap="round" />
            ))}
          </svg>
        </div>
      </motion.div>
    </section>
  )
}

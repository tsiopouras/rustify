import { BLUE_DEEP, BLUE_LIGHT } from '../brand'

// The Rustify mark: a blue gradient disc with five white sound bars.
export default function Logo({ size = 20, id = 'logo' }: { size?: number; id?: string }) {
  return (
    <svg width={size} height={size} viewBox="0 0 512 512" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
      <defs>
        <linearGradient id={id} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor={BLUE_LIGHT} />
          <stop offset="1" stopColor={BLUE_DEEP} />
        </linearGradient>
      </defs>
      <circle cx="256" cy="256" r="256" fill={`url(#${id})`} />
      <g fill="#fff">
        <rect x="101" y="209" width="44" height="92" rx="22" />
        <rect x="167" y="168" width="44" height="177" rx="22" />
        <rect x="233" y="130" width="44" height="252" rx="22" />
        <rect x="300" y="168" width="44" height="177" rx="22" />
        <rect x="367" y="209" width="44" height="92" rx="22" />
      </g>
    </svg>
  )
}

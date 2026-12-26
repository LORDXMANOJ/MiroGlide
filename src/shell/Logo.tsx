import { useId } from "react";

/** MiroGlide mark: a cursor gliding into a phone. Same artwork as src-tauri/icons/source.svg. */
export function Logo({ size = 24, className }: { size?: number; className?: string }) {
  const id = useId();
  return (
    <svg width={size} height={size} viewBox="64 64 896 896" className={className} aria-hidden="true">
      <defs>
        <linearGradient id={`${id}bg`} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#6b5cf0" />
          <stop offset="1" stopColor="#14a3c7" />
        </linearGradient>
        <linearGradient id={`${id}sh`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#fff" stopOpacity=".28" />
          <stop offset=".5" stopColor="#fff" stopOpacity="0" />
        </linearGradient>
      </defs>
      <rect x="64" y="64" width="896" height="896" rx="216" fill={`url(#${id}bg)`} />
      <rect x="64" y="64" width="896" height="896" rx="216" fill={`url(#${id}sh)`} />
      <rect x="540" y="236" width="260" height="500" rx="62" fill="none" stroke="#fff" strokeWidth="44" />
      <path
        d="M232 330 L232 690 L322 606 L384 744 L444 716 L384 584 L506 580 Z"
        fill="#fff"
        stroke="#fff"
        strokeWidth="20"
        strokeLinejoin="round"
      />
    </svg>
  );
}

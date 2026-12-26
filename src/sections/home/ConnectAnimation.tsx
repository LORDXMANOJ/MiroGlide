/**
 * Looping "how to connect" illustration (pure SVG + CSS, no video file).
 * Scene 0: turn on USB debugging. Scene 1: plug in the cable. Scene 2: tap Allow.
 * The parent owns the current scene so the step list beside it stays in sync.
 */
import "./connect-animation.css";

export const SCENE_MS = 4200;

export function ConnectAnimation({ scene }: { scene: number }) {
  return (
    <svg
      className={`ca scene-${scene}`}
      viewBox="10 22 444 296"
      role="img"
      aria-label="Animation: turn on USB debugging on your phone, plug it into this PC with a USB cable, then tap Allow on the phone."
    >
      <defs>
        <linearGradient id="ca-screen" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#1d1f26" />
          <stop offset="1" stopColor="#14151a" />
        </linearGradient>
        <linearGradient id="ca-phone" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#1d1f26" />
          <stop offset="1" stopColor="#101115" />
        </linearGradient>
      </defs>

      {/* ---------- Laptop ---------- */}
      <g className="ca-laptop">
        <rect x="34" y="78" width="204" height="134" rx="10" fill="url(#ca-screen)" stroke="rgba(255,255,255,.45)" strokeWidth="3" />
        <path d="M18 216 h236 l-10 14 h-216 z" fill="rgba(255,255,255,.2)" stroke="rgba(255,255,255,.45)" strokeWidth="2" strokeLinejoin="round" />
        {/* laptop screen: waiting -> connected */}
        <g className="ca-pc-wait">
          <text x="136" y="140" textAnchor="middle" className="ca-t ca-t--md">MiroGlide</text>
          <circle className="ca-dot ca-dot--1" cx="122" cy="160" r="3.5" />
          <circle className="ca-dot ca-dot--2" cx="136" cy="160" r="3.5" />
          <circle className="ca-dot ca-dot--3" cx="150" cy="160" r="3.5" />
        </g>
        <g className="ca-pc-done">
          <circle cx="136" cy="134" r="17" fill="var(--green)" />
          <path d="M127 134 l6 6 l12 -13" fill="none" stroke="#fff" strokeWidth="3.5" strokeLinecap="round" strokeLinejoin="round" />
          <text x="136" y="174" textAnchor="middle" className="ca-t ca-t--md">Connected</text>
        </g>
      </g>

      {/* ---------- Cable (scenes 1-2) ---------- */}
      <g className="ca-cable">
        <path
          className="ca-cable__line"
          d="M246 222 C 300 222, 296 312, 380 312 L 380 300"
          fill="none"
          stroke="rgba(255,255,255,.8)"
          strokeWidth="4"
          strokeLinecap="round"
          pathLength={100}
        />
        <rect className="ca-cable__plug" x="373" y="290" width="14" height="12" rx="2.5" fill="#e8e8ee" />
      </g>

      {/* ---------- Phone ---------- */}
      <g className="ca-phone">
        <rect x="318" y="30" width="124" height="258" rx="22" fill="url(#ca-phone)" stroke="rgba(255,255,255,.55)" strokeWidth="3" />
        <rect x="326" y="40" width="108" height="238" rx="15" fill="url(#ca-screen)" />
        <rect x="368" y="46" width="24" height="5" rx="2.5" fill="rgba(0,0,0,.55)" />
      </g>

      {/* Scene 0: Settings > Developer options > USB debugging */}
      <g className="ca-s ca-s0">
        <text x="336" y="72" className="ca-t ca-t--sm ca-t--strong">Developer options</text>
        <rect x="334" y="84" width="92" height="22" rx="6" className="ca-row" />
        <rect x="334" y="110" width="92" height="22" rx="6" className="ca-row" />
        <rect x="334" y="136" width="92" height="30" rx="7" className="ca-row ca-row--hi" />
        <text x="340" y="149" className="ca-t ca-t--xs ca-t--strong">USB</text>
        <text x="340" y="159" className="ca-t ca-t--xs ca-t--strong">debugging</text>
        <rect className="ca-toggle" x="398" y="145" width="22" height="13" rx="6.5" />
        <circle className="ca-knob" cx="404.5" cy="151.5" r="4.6" fill="#fff" />
        <rect x="334" y="170" width="92" height="22" rx="6" className="ca-row" />
        <rect x="334" y="196" width="92" height="22" rx="6" className="ca-row" />
        <circle className="ca-tap ca-tap--s0" cx="410" cy="151.5" r="11" />
      </g>

      {/* Scene 1: charging bolt when the cable goes in */}
      <g className="ca-s ca-s1">
        <circle cx="380" cy="150" r="26" fill="rgba(48,209,88,.18)" stroke="rgba(48,209,88,.5)" strokeWidth="2" className="ca-bolt-ring" />
        <path className="ca-bolt" d="M384 134 l-14 20 h9 l-4 15 l15 -21 h-9 z" fill="#8af0aa" />
        <text x="380" y="198" textAnchor="middle" className="ca-t ca-t--xs ca-bolt-text">Plugged in</text>
      </g>

      {/* Scene 2: "Allow USB debugging?" dialog */}
      <g className="ca-s ca-s2">
        <rect x="326" y="40" width="108" height="238" rx="15" fill="rgba(0,0,0,.45)" />
        <g className="ca-dialog">
          <rect x="332" y="112" width="96" height="102" rx="11" fill="#2b2d35" stroke="rgba(255,255,255,.14)" />
          <text x="340" y="131" className="ca-t ca-t--sm ca-t--strong">Allow USB</text>
          <text x="340" y="143" className="ca-t ca-t--sm ca-t--strong">debugging?</text>
          <rect x="340" y="152" width="76" height="4" rx="2" fill="rgba(255,255,255,.22)" />
          <rect x="340" y="160" width="58" height="4" rx="2" fill="rgba(255,255,255,.22)" />
          <rect x="340" y="171" width="8" height="8" rx="2" fill="var(--accent)" />
          <text x="352" y="178" className="ca-t ca-t--xxs">Always allow</text>
          <text x="346" y="203" className="ca-t ca-t--xs ca-t--muted">Cancel</text>
          <rect className="ca-allow-bg" x="390" y="192" width="32" height="16" rx="8" />
          <text x="406" y="203" textAnchor="middle" className="ca-t ca-t--xs ca-allow">Allow</text>
        </g>
        <circle className="ca-tap ca-tap--s2" cx="406" cy="200" r="11" />
      </g>
    </svg>
  );
}

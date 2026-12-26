import { useId } from "react";
import type { GlideEdge } from "../../lib/ipc";

const PC = { w: 150, h: 94 };
const PHONE = { w: 42, h: 84 };

/** Where the PC and the phone sit for the edge the phone is behind (260 x 168 drawing). */
const LAYOUT: Record<GlideEdge, { pc: [number, number]; phone: [number, number]; flat?: boolean }> = {
  Right: { pc: [26, 37], phone: [192, 42] },
  Left: { pc: [84, 37], phone: [26, 42] },
  Top: { pc: [55, 66], phone: [88, 8], flat: true },
  Bottom: { pc: [55, 8], phone: [88, 118], flat: true },
};

function edgeLine(edge: GlideEdge, [x, y]: [number, number]): string {
  const inset = 14;
  if (edge === "Left") return `M${x} ${y + inset}V${y + PC.h - inset}`;
  if (edge === "Right") return `M${x + PC.w} ${y + inset}V${y + PC.h - inset}`;
  if (edge === "Top") return `M${x + inset} ${y}H${x + PC.w - inset}`;
  return `M${x + inset} ${y + PC.h}H${x + PC.w - inset}`;
}

/**
 * This PC with the phone docked at its Glide edge, as it feels to use: chosen edges are lit
 * and the cursor is where your mouse is. Decorative; the text beside it says the same.
 */
export function DeskMap({ edges, on, captured, battery }: { edges: GlideEdge[]; on: boolean; captured: boolean; battery: number | null }) {
  const clip = useId();
  const { pc, phone, flat } = LAYOUT[edges.includes("Right") ? "Right" : (edges[0] ?? "Right")];
  const w = flat ? PHONE.h : PHONE.w;
  const h = flat ? PHONE.w : PHONE.h;
  const level = ((battery ?? 0) / 100) * h;
  const [cx, cy] = captured ? [phone[0] + w / 2 - 5, phone[1] + h / 2 - 7] : [pc[0] + PC.w / 2 - 5, pc[1] + PC.h / 2 - 7];
  return (
    <svg className={on ? "desk" : "desk desk--off"} viewBox="25 0 210 168" aria-hidden="true">
      <rect className="desk__pc" x={pc[0]} y={pc[1]} width={PC.w} height={PC.h} rx="9" />
      <text className="desk__label" x={pc[0] + 12} y={pc[1] + 20}>
        This PC
      </text>
      <clipPath id={clip}>
        <rect x={phone[0]} y={phone[1]} width={w} height={h} rx="9" />
      </clipPath>
      <rect className="desk__phone" x={phone[0]} y={phone[1]} width={w} height={h} rx="9" />
      <rect className="desk__level" clipPath={`url(#${clip})`} x={phone[0]} y={phone[1] + h - level} width={w} height={level} />
      {edges.map((e) => (
        <path key={e} className="desk__edge" d={edgeLine(e, pc)} />
      ))}
      <path className="desk__cursor" style={{ transform: `translate(${cx}px, ${cy}px)` }} d="M0 0v13.5l3.4-3 2.3 5 2.2-1-2.2-4.8h4.5z" />
    </svg>
  );
}

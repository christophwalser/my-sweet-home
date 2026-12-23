// On-screen stick of the viewer: walks in the virtual visit, moves the 3D view.

import { useEffect, useRef, useState } from "react";
import { stickVector } from "./touch";

/** Distance in CSS pixels at which the stick is pushed fully. */
const RADIUS = 48;

export default function Stick({
  label,
  right = false,
  onMove,
}: {
  label: string;
  /** For the right thumb */
  right?: boolean;
  onMove: (forward: number, side: number) => void;
}) {
  const finger = useRef<{ id: number; x: number; y: number } | null>(null);
  const [knob, setKnob] = useState<[number, number]>([0, 0]);
  const move = useRef(onMove);
  move.current = onMove;

  // Nothing moves on when the stick disappears
  useEffect(() => () => move.current(0, 0), []);

  const push = (dx: number, dy: number) => {
    const k = Math.min(1, RADIUS / (Math.hypot(dx, dy) || 1));
    setKnob([dx * k, dy * k]);
    const v = stickVector(dx, dy, RADIUS);
    onMove(v.forward, v.side);
  };
  const release = (e: React.PointerEvent) => {
    if (finger.current?.id !== e.pointerId) return;
    finger.current = null;
    push(0, 0);
  };

  return (
    <div
      className={right ? "viewer-stick right" : "viewer-stick"}
      role="application"
      aria-label={label}
      onPointerDown={(e) => {
        if (finger.current) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        const r = e.currentTarget.getBoundingClientRect();
        finger.current = { id: e.pointerId, x: r.left + r.width / 2, y: r.top + r.height / 2 };
        push(e.clientX - finger.current.x, e.clientY - finger.current.y);
      }}
      onPointerMove={(e) => {
        const f = finger.current;
        if (f?.id === e.pointerId) push(e.clientX - f.x, e.clientY - f.y);
      }}
      onPointerUp={release}
      onPointerCancel={release}
      onContextMenu={(e) => e.preventDefault()}
    >
      <div style={{ transform: `translate(${knob[0]}px, ${knob[1]}px)` }} />
    </div>
  );
}

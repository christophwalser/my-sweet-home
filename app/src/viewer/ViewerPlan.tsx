// The plan of the viewer: shows a level, moves with one finger, zooms with
// two, a double tap fits it. A tap puts the person of the virtual visit there. Nothing of the
// home can be selected or changed.

import { useCallback, useEffect, useMemo, useRef } from "react";
import { docResourceUrl } from "../api";
import { forEachPiece, type Pt } from "../model";
import { drawPlan, type PlanInput, planBounds, type ViewTransform } from "../plan2d/drawPlan";
import { DARK, LIGHT } from "../plan2d/planColors";
import { sectionCut } from "../plan2d/section";
import { topView } from "../plan2d/topView";
import { useStore } from "../store";
import { useDarkMode } from "../ui/uiStore";
import { levelOfEye } from "../view3d/visitor";
import { putPerson } from "./personOnPlan";
import { handlePoint, moveView, personUnder, yawTowards } from "./touch";
import { useViewer } from "./viewerStore";

/** Space around the fitted home in CSS pixels. */
const MARGIN = 14;
/** Pixels per centimeter: from a whole parcel to a single door frame. */
const MIN_SCALE = 0.01;
const MAX_SCALE = 20;
/** Two taps within this time and distance (CSS pixels) fit the home. */
const DOUBLE_TAP_MS = 300;
const TAP_SLOP = 24;
/** A finger that moves less than this (CSS pixels) taps. */
const MOVE_SLOP = 8;
/** The person on the plan in CSS pixels: body, distance and size of its handle, reach of a finger. */
const BODY = 11;
const HANDLE = 46;
const HANDLE_SIZE = 7;
const REACH = 24;

/** Draws the person with the direction it looks in; `at` in canvas pixels. */
function drawPerson(ctx: CanvasRenderingContext2D, at: Pt, yaw: number, fov: number): void {
  const k = devicePixelRatio;
  const color = "#2f6fde";
  const dir = Math.atan2(Math.cos(yaw), -Math.sin(yaw));
  const handle = handlePoint({ x: at[0], y: at[1], yaw }, HANDLE * k);
  ctx.save();
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.fillStyle = color;
  ctx.globalAlpha = 0.3;
  ctx.beginPath();
  ctx.moveTo(at[0], at[1]);
  ctx.arc(at[0], at[1], HANDLE * k, dir - fov / 2, dir + fov / 2);
  ctx.fill();
  ctx.globalAlpha = 1;
  ctx.strokeStyle = "#ffffff";
  ctx.lineWidth = 2 * k;
  for (const [p, r] of [
    [at, BODY],
    [handle, HANDLE_SIZE],
  ] as [Pt, number][]) {
    ctx.beginPath();
    ctx.arc(p[0], p[1], r * k, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
  }
  ctx.restore();
}

/** Part of the plan that was shown last, to come back to it from the 3D view. */
let kept: {
  home: number | undefined;
  width: number;
  height: number;
  view: ViewTransform;
  fitted: boolean;
} | null = null;

export default function ViewerPlan() {
  const opened = useStore((s) => s.opened);
  const levelId = useStore((s) => s.selectedLevel);
  const colors = useDarkMode() ? DARK : LIGHT;
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const view = useRef<ViewTransform>({ scale: 1, offsetX: 0, offsetY: 0 });
  const fingers = useRef(new Map<number, Pt>());
  const person = useViewer((s) => s.person);
  /** What the only finger does: nothing yet, moves the plan, or moves or turns the person */
  const drag = useRef<{ start: Pt; kind: "tap" | "plan" | "move" | "turn" } | null>(null);
  const tapTimer = useRef(0);
  const lastTap = useRef<{ time: number; at: Pt } | null>(null);
  const frame = useRef(0);
  const drawRef = useRef<() => void>(() => {});
  const images = useRef<{ doc: number; map: Map<string, HTMLImageElement> } | null>(null);

  const redraw = useCallback(() => {
    if (frame.current) return;
    frame.current = requestAnimationFrame(() => {
      frame.current = 0;
      drawRef.current();
    });
  }, []);
  useEffect(
    () => () => {
      cancelAnimationFrame(frame.current);
      frame.current = 0;
      clearTimeout(tapTimer.current);
    },
    [],
  );

  const input = useMemo<PlanInput | null>(() => {
    if (!opened) return null;
    if (images.current?.doc !== opened.id) images.current = { doc: opened.id, map: new Map() };
    const { map } = images.current;
    const load = (key: string | null | undefined, full = false) => {
      if (!key || map.has(key)) return;
      const img = new Image();
      img.crossOrigin = "anonymous";
      img.onload = img.onerror = redraw;
      img.src = docResourceUrl(opened.id, key, full);
      map.set(key, img);
    };
    forEachPiece(opened.home.furniture, (p) => load(p.attrs.plan_icon ?? p.attrs.icon));
    for (const room of opened.home.rooms) {
      load(room.textures?.find((x) => x.role === "floorTexture")?.image);
    }
    // Their size in the plan counts their pixels
    load(opened.home.background_image?.image, true);
    for (const l of opened.home.levels) load(l.background_image?.image, true);
    return {
      home: opened.home,
      wallShapes: opened.wallShapes,
      doorsteps: opened.doorsteps,
      levelId: opened.home.levels.length ? levelId : null,
      icons: map,
      topView: (p) => topView(p, opened.id, redraw),
      section: (p, height) => sectionCut(p, opened.id, height, redraw),
    };
  }, [opened, levelId, redraw]);

  const level = input?.levelId ?? null;
  /** The person, if it is on the shown level */
  const shown =
    opened && person && (level === null || levelOfEye(opened.home, person.z, level) === level)
      ? person
      : null;
  const toCanvas = (p: Pt): Pt => [
    p[0] * view.current.scale + view.current.offsetX,
    p[1] * view.current.scale + view.current.offsetY,
  ];
  const toPlan = (p: Pt): Pt => [
    (p[0] - view.current.offsetX) / view.current.scale,
    (p[1] - view.current.offsetY) / view.current.scale,
  ];
  const put = (at: Pt) => {
    if (!opened) return;
    useViewer.setState({ person: putPerson(opened.home, level, toPlan(at), person) });
  };

  drawRef.current = () => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx || !input || !(view.current.scale > 0)) return;
    drawPlan(ctx, canvas.width, canvas.height, view.current, input, colors, { grid: false });
    if (shown) drawPerson(ctx, toCanvas([shown.x, shown.y]), shown.yaw, shown.fov);
  };

  const fit = useRef(() => {});
  /** An empty home is fitted when there is something to see */
  const fitted = useRef(false);
  fit.current = () => {
    const canvas = canvasRef.current;
    const b = input && planBounds(input);
    if (!canvas || !b) return;
    fitted.current = true;
    const margin = MARGIN * devicePixelRatio;
    const scale = Math.max(
      MIN_SCALE,
      Math.min(
        (canvas.width - 2 * margin) / Math.max(b[2] - b[0], 100),
        (canvas.height - 2 * margin) / Math.max(b[3] - b[1], 100),
      ),
    );
    view.current = {
      scale,
      offsetX: canvas.width / 2 - ((b[0] + b[2]) / 2) * scale,
      offsetY: canvas.height / 2 - ((b[1] + b[3]) / 2) * scale,
    };
    redraw();
  };

  // Also when the phone is turned
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ro = new ResizeObserver(() => {
      canvas.width = Math.max(1, Math.round(canvas.clientWidth * devicePixelRatio));
      canvas.height = Math.max(1, Math.round(canvas.clientHeight * devicePixelRatio));
      const { width, height } = canvas;
      const home = useStore.getState().opened?.view;
      if (kept && kept.home === home && kept.width === width && kept.height === height) {
        view.current = kept.view;
        fitted.current = kept.fitted;
        redraw();
      } else fit.current();
      kept = null;
    });
    ro.observe(canvas);
    return () => {
      ro.disconnect();
      const home = useStore.getState().opened?.view;
      const { width, height } = canvas;
      kept = { home, width, height, view: view.current, fitted: fitted.current };
    };
  }, [redraw]);

  // Another home is fitted; another level and changes of the home keep the place, so that the
  // levels can be compared
  const shownHome = opened?.view;
  // biome-ignore lint/correctness/useExhaustiveDependencies: only for another home
  useEffect(() => fit.current(), [shownHome]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: when the home changed
  useEffect(() => {
    if (!fitted.current) fit.current();
  }, [input]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: draws what changed
  useEffect(redraw, [input, colors, person]);

  const at = (e: React.PointerEvent): Pt => {
    const r = e.currentTarget.getBoundingClientRect();
    return [(e.clientX - r.left) * devicePixelRatio, (e.clientY - r.top) * devicePixelRatio];
  };
  const lift = (e: React.PointerEvent) => {
    const p = fingers.current.get(e.pointerId);
    fingers.current.delete(e.pointerId);
    const d = drag.current;
    drag.current = null;
    if (!p || d?.kind !== "tap" || e.type !== "pointerup") return;
    // Not before it is clear that it is no double tap
    clearTimeout(tapTimer.current);
    tapTimer.current = window.setTimeout(() => putRef.current(p), DOUBLE_TAP_MS);
  };
  const putRef = useRef(put);
  putRef.current = put;

  return (
    <canvas
      ref={canvasRef}
      className="viewer-plan"
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        const p = at(e);
        if (fingers.current.size < 2) fingers.current.set(e.pointerId, p);
        const last = lastTap.current;
        lastTap.current = null;
        clearTimeout(tapTimer.current);
        drag.current = null;
        if (fingers.current.size > 1) return;
        const slop = TAP_SLOP * devicePixelRatio;
        const near = last && Math.hypot(p[0] - last.at[0], p[1] - last.at[1]) < slop;
        if (near && e.timeStamp - last.time < DOUBLE_TAP_MS) {
          fit.current();
          return;
        }
        lastTap.current = { time: e.timeStamp, at: p };
        const k = devicePixelRatio;
        const [x, y] = shown ? toCanvas([shown.x, shown.y]) : [0, 0];
        const taken = shown && personUnder({ x, y, yaw: shown.yaw }, p, HANDLE * k, REACH * k);
        drag.current = { start: p, kind: taken ?? "tap" };
      }}
      onPointerMove={(e) => {
        if (!fingers.current.has(e.pointerId)) return;
        const from = [...fingers.current.values()];
        fingers.current.set(e.pointerId, at(e));
        const to = [...fingers.current.values()];
        const d = drag.current;
        if (d) {
          const moved = Math.hypot(to[0][0] - d.start[0], to[0][1] - d.start[1]);
          if (d.kind === "tap" && moved > MOVE_SLOP * devicePixelRatio) d.kind = "plan";
          // The current one: several moves can come before the next drawing
          const { person } = useViewer.getState();
          if (person && d.kind === "turn") {
            const yaw = yawTowards(person, toPlan(to[0]));
            useViewer.setState({ person: { ...person, yaw } });
          } else if (person && d.kind === "move") {
            const [ax, ay] = toPlan(from[0]);
            const [bx, by] = toPlan(to[0]);
            useViewer.setState({
              person: { ...person, x: person.x + bx - ax, y: person.y + by - ay },
            });
          }
          if (d.kind !== "plan") return;
        }
        view.current = moveView(view.current, from, to, MIN_SCALE, MAX_SCALE);
        redraw();
      }}
      onPointerUp={lift}
      onPointerCancel={lift}
    />
  );
}

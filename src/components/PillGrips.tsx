import { invoke } from "@tauri-apps/api/core";
import { useRef, type PointerEvent } from "react";

type Edge = "left" | "right" | "bottom";

const EDGES: Edge[] = ["left", "right", "bottom"];
const BAR_HEIGHT = 56;

/** Size shown while an edge is held, before the window is fitted to it. */
export interface PillPreview {
  width: number;
  scale: number;
  keepRight: boolean;
}

interface Drag {
  edge: Edge;
  x: number;
  y: number;
  from: PillPreview;
  to: PillPreview;
  room: Promise<unknown>;
}

function clamp(value: number, min: number, max: number) {
  return Math.min(max, Math.max(min, Math.round(value)));
}

interface PillGripsProps {
  width: number;
  scale: number;
  onPreview: (preview: PillPreview | null) => void;
}

/** Handles on the collapsed bar: the sides set its width, the bottom sets its scale. */
export function PillGrips({ width, scale, onPreview }: PillGripsProps) {
  const drag = useRef<Drag | null>(null);

  const start = (edge: Edge) => (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || drag.current) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    const from = { width, scale, keepRight: edge === "left" };
    // The preview comes first so the pill is already held to the right edge when the window grows.
    onPreview(from);
    drag.current = {
      edge,
      x: e.screenX,
      y: e.screenY,
      from,
      to: from,
      room: invoke("open_pill_drag", { keepRight: from.keepRight }).catch(() => {}),
    };
  };

  const move = (e: PointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (!d) return;
    if (d.edge === "bottom") {
      const next = d.from.scale + ((e.screenY - d.y) / BAR_HEIGHT) * 100;
      d.to = { ...d.from, scale: clamp(next, 80, 150) };
    } else {
      const delta = (e.screenX - d.x) / (d.from.scale / 100);
      const next = d.from.width + (d.edge === "right" ? delta : -delta);
      d.to = { ...d.from, width: clamp(next, 180, 420) };
    }
    onPreview(d.to);
  };

  const end = async () => {
    const d = drag.current;
    if (!d) return;
    drag.current = null;
    await d.room;
    try {
      await invoke("set_pill_size", { ...d.to });
    } catch {
      // The state event keeps the bar in step with the window
    }
    onPreview(null);
  };

  return (
    <>
      {EDGES.map((edge) => (
        <div
          key={edge}
          className={`pill-grip is-${edge}`}
          onPointerDown={start(edge)}
          onPointerMove={move}
          onPointerUp={() => void end()}
          onPointerCancel={() => void end()}
        />
      ))}
    </>
  );
}

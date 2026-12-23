import { invoke } from "@tauri-apps/api/core";
import { useRef, type PointerEvent } from "react";
import type { Strings } from "../i18n";

type Edge = "left" | "right" | "bottom";

const EDGES: Edge[] = ["left", "right", "bottom"];
const BAR_HEIGHT = 56;

interface Drag {
  edge: Edge;
  x: number;
  y: number;
  width: number;
  scale: number;
  nextWidth: number;
  nextScale: number;
  moved: boolean;
}

function clamp(value: number, min: number, max: number) {
  return Math.min(max, Math.max(min, Math.round(value)));
}

/** Handles on the collapsed bar: the sides set its width, the bottom sets its scale. */
export function PillGrips({ width, scale, t }: { width: number; scale: number; t: Strings }) {
  const drag = useRef<Drag | null>(null);
  const busy = useRef(false);
  const pending = useRef(false);

  // One resize at a time, always with the newest values.
  const send = async (persist: boolean) => {
    const d = drag.current;
    if (!d) return;
    if (busy.current && !persist) {
      pending.current = true;
      return;
    }
    busy.current = true;
    try {
      await invoke("set_pill_size", {
        width: d.nextWidth,
        scale: d.nextScale,
        keepRight: d.edge === "left",
        persist,
      });
    } catch {
      // The state event keeps the bar in step with the window
    }
    busy.current = false;
    if (pending.current && drag.current) {
      pending.current = false;
      void send(false);
    }
  };

  const start = (edge: Edge) => (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = {
      edge,
      x: e.screenX,
      y: e.screenY,
      width,
      scale,
      nextWidth: width,
      nextScale: scale,
      moved: false,
    };
  };

  const move = (e: PointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (!d) return;
    if (d.edge === "bottom") {
      d.nextScale = clamp(d.scale + ((e.screenY - d.y) / BAR_HEIGHT) * 100, 80, 150);
    } else {
      const delta = (e.screenX - d.x) / (d.scale / 100);
      d.nextWidth = clamp(d.width + (d.edge === "right" ? delta : -delta), 180, 420);
    }
    d.moved = true;
    void send(false);
  };

  const end = () => {
    if (!drag.current) return;
    pending.current = false;
    if (drag.current.moved) void send(true);
    drag.current = null;
  };

  return (
    <>
      {EDGES.map((edge) => (
        <div
          key={edge}
          className={`pill-grip is-${edge}`}
          title={edge === "bottom" ? t.pillScale : t.pillWidth}
          onPointerDown={start(edge)}
          onPointerMove={move}
          onPointerUp={end}
          onPointerCancel={end}
        />
      ))}
    </>
  );
}

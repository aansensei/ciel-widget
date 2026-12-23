import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState, type CSSProperties } from "react";
import type { Strings } from "../i18n";
import type { AppSnapshot } from "../types";

interface SliderProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  unit: string;
  onChange: (value: number) => void;
  onDone: () => void;
}

function Slider({ label, value, min, max, step, unit, onChange, onDone }: SliderProps) {
  const fill = { "--fill-to": `${((value - min) / (max - min)) * 100}%` } as CSSProperties;
  return (
    <label className="slider-row">
      <span>{label}</span>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        style={fill}
        onChange={(e) => onChange(Number(e.target.value))}
        onPointerUp={onDone}
        onKeyUp={onDone}
        onBlur={onDone}
      />
      <output>
        {value}
        {unit}
      </output>
    </label>
  );
}

/** Width and scale of the collapsed bar, saved when a slider is released. */
export function PillSizeForm({ snapshot, t }: { snapshot: AppSnapshot; t: Strings }) {
  const [width, setWidth] = useState(snapshot.pillWidth);
  const [scale, setScale] = useState(snapshot.pillScale);
  useEffect(() => setWidth(snapshot.pillWidth), [snapshot.pillWidth]);
  useEffect(() => setScale(snapshot.pillScale), [snapshot.pillScale]);

  const save = () => {
    if (width !== snapshot.pillWidth || scale !== snapshot.pillScale) {
      void invoke("set_pill_size", { width, scale });
    }
  };

  return (
    <div className="field">
      <span className="field-label">{t.pillLabel}</span>
      <div className="card">
        <Slider label={t.pillWidth} value={width} min={180} max={420} step={4} unit="px" onChange={setWidth} onDone={save} />
        <Slider label={t.pillScale} value={scale} min={80} max={150} step={5} unit="%" onChange={setScale} onDone={save} />
      </div>
      <p className="field-msg">{t.pillHint}</p>
    </div>
  );
}

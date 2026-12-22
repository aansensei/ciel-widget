import { Minimize2, Pin, PinOff, X } from "lucide-react";
import type { Strings } from "../i18n";

interface WindowControlsProps {
  t: Strings;
  pinned: boolean;
  onTogglePin: () => void;
  onCollapse: () => void;
  onClose: () => void;
}

/** Pin, collapse and close, shown at the top of every screen. */
export function WindowControls({ t, pinned, onTogglePin, onCollapse, onClose }: WindowControlsProps) {
  const pinLabel = pinned ? t.unpin : t.pin;
  return (
    <>
      <button
        type="button"
        className={`icon-btn ${pinned ? "is-active" : ""}`}
        aria-label={pinLabel}
        title={pinLabel}
        aria-pressed={pinned}
        onClick={onTogglePin}
      >
        {pinned ? <PinOff size={15} strokeWidth={1.75} /> : <Pin size={15} strokeWidth={1.75} />}
      </button>
      <button
        type="button"
        className="icon-btn"
        aria-label={t.collapse}
        title={t.collapse}
        onClick={onCollapse}
      >
        <Minimize2 size={15} strokeWidth={1.75} />
      </button>
      <button type="button" className="icon-btn" aria-label={t.quit} title={t.quit} onClick={onClose}>
        <X size={16} strokeWidth={1.85} />
      </button>
    </>
  );
}

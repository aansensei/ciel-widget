import { useEffect, useRef } from "react";
import type { Strings } from "../i18n";

interface QuitDialogProps {
  t: Strings;
  onHide: () => void;
  onQuit: () => void;
  onClose: () => void;
}

export function QuitDialog({ t, onHide, onQuit, onClose }: QuitDialogProps) {
  const ref = useRef<HTMLDialogElement>(null);

  // A modal dialog traps focus and closes on Escape by itself.
  useEffect(() => {
    ref.current?.showModal();
  }, []);

  return (
    <dialog ref={ref} className="quit-dialog" aria-labelledby="quit-title" onClose={onClose}>
      <h2 id="quit-title">{t.quitTitle}</h2>
      <p>{t.quitHint}</p>
      <button
        type="button"
        className="btn-flat primary"
        autoFocus
        onClick={() => {
          onClose();
          onHide();
        }}
      >
        {t.hideToTray}
      </button>
      <button type="button" className="btn-flat danger" onClick={onQuit}>
        {t.quit}
      </button>
      <button type="button" className="btn-flat" onClick={onClose}>
        {t.cancel}
      </button>
    </dialog>
  );
}

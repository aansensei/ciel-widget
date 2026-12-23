import { invoke } from "@tauri-apps/api/core";

const INTERACTIVE = "button, a, input, select, textarea, label, summary, [role='button'], .pill-grip";

/**
 * `data-window-drag` marks an element that moves the window when pressed directly.
 * `data-window-drag="deep"` covers everything inside it except controls.
 */
function isDragHandle(target: Element) {
  if (target.closest(INTERACTIVE)) return false;
  return target.hasAttribute("data-window-drag") || target.closest('[data-window-drag="deep"]') !== null;
}

// The window is moved by Ciel itself: the built-in drag region stops working after one plain click.
document.addEventListener("mousedown", (e) => {
  if (e.button !== 0 || !(e.target instanceof Element) || !isDragHandle(e.target)) return;
  e.preventDefault();
  void invoke("drag_window").catch(() => {});
});

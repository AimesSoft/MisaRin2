// Co-located Web native Floating Card Drag Bar (`id: floating_drag_bar`).
// Tracks pointer motion via global viewport coordinates (`clientX` / `clientY`)
// with `setPointerCapture` so moving the parent card never introduces feedback jitter.

export function mount({ host, props, actions, theme, effect, onCleanup }) {
  host.style.cssText =
    "width:100%;height:100%;display:flex;align-items:center;gap:6px;padding:0 6px 0 8px;" +
    "box-sizing:border-box;overflow:hidden;cursor:grab;user-select:none;" +
    "-webkit-user-select:none;touch-action:none;";

  const grip = document.createElement("span");
  grip.textContent = "⋮⋮";
  grip.style.cssText =
    "flex:0 0 auto;font-size:11px;line-height:1;opacity:0.45;pointer-events:none;letter-spacing:-1px;";

  const titleEl = document.createElement("span");
  titleEl.style.cssText =
    "flex:1 1 auto;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;" +
    "font-size:12px;font-weight:600;line-height:1.2;pointer-events:none;";

  host.appendChild(grip);
  host.appendChild(titleEl);

  const state = {
    cardId: "",
    activePointerId: null,
    lastClientX: 0,
    lastClientY: 0,
  };

  const onPointerDown = (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    state.activePointerId = e.pointerId;
    state.lastClientX = e.clientX;
    state.lastClientY = e.clientY;
    host.style.cursor = "grabbing";
    try {
      host.setPointerCapture(e.pointerId);
    } catch {
      // Ignore
    }
    const bridge = globalThis.__misarinBridge;
    if (state.cardId && bridge && typeof bridge.cardFocus === "function") {
      bridge.cardFocus(state.cardId);
    }
    actions.focusCard?.();
  };

  const onPointerMove = (e) => {
    if (e.pointerId !== state.activePointerId) return;
    const dx = e.clientX - state.lastClientX;
    const dy = e.clientY - state.lastClientY;
    state.lastClientX = e.clientX;
    state.lastClientY = e.clientY;
    if (!state.cardId || (Math.abs(dx) <= 1e-4 && Math.abs(dy) <= 1e-4)) return;
    const bridge = globalThis.__misarinBridge;
    if (bridge && typeof bridge.cardDrag === "function") {
      bridge.cardDrag(state.cardId, dx, dy);
    }
  };

  const onPointerUp = (e) => {
    if (e.pointerId !== state.activePointerId) return;
    try {
      if (host.hasPointerCapture(e.pointerId)) {
        host.releasePointerCapture(e.pointerId);
      }
    } catch {
      // Ignore
    }
    state.activePointerId = null;
    host.style.cursor = "grab";
  };

  host.addEventListener("pointerdown", onPointerDown);
  host.addEventListener("pointermove", onPointerMove);
  host.addEventListener("pointerup", onPointerUp);
  host.addEventListener("pointercancel", onPointerUp);

  effect(() => {
    const isDark = Boolean(theme.dark());
    const textColor =
      typeof theme.textPrimary === "function"
        ? theme.textPrimary()
        : isDark
          ? "#eceef2"
          : "#1e2025";
    state.cardId = String(props.cardId?.() ?? "");
    titleEl.textContent = String(props.title?.() ?? "");
    titleEl.style.color = textColor;
    grip.style.color = textColor;
  });

  onCleanup(() => {
    host.removeEventListener("pointerdown", onPointerDown);
    host.removeEventListener("pointermove", onPointerMove);
    host.removeEventListener("pointerup", onPointerUp);
    host.removeEventListener("pointercancel", onPointerUp);
  });
}

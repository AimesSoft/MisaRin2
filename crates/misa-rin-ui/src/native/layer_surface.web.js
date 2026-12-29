// A single pointer target over the thumbnail, text, badges and trailing space.
// The visibility control and the row's native context menu stay independent.
export function mount({ host, props, actions, effect, onCleanup }) {
  const button = document.createElement("button");
  button.type = "button";
  button.style.cssText = "display:block;width:100%;height:100%;padding:0;margin:0;border:0;border-radius:2px;background:transparent;cursor:pointer;touch-action:manipulation;user-select:none;-webkit-user-select:none;-webkit-touch-callout:none;";
  host.append(button);

  let press = null;
  let dragged = false;
  let pendingCollapse = false;
  let suppressClick = false;
  let editor = null;
  const select = () => { if (!props.selected()) actions.selectRow(); };
  function moveTo(row, commit) {
    const target = row === props.rowIndex() ? -1 : row;
    if (props.moveTo() !== target) actions.setMoveTo(target);
    if (commit && target >= 0) {
      actions.reorder();
      actions.setMoveTo(-1);
    }
  }
  function dragPosition(y) {
    // Measure from the original grab point even when the list scrolls.
    const rect = button.getBoundingClientRect();
    const dy = y - rect.top - press.localY;
    return Math.max(0, Math.min(props.rowCount() - 1, press.row + dy / Math.max(1, rect.height)));
  }
  function cancelDrag(event) {
    if (!press || (event && press.id !== event.pointerId)) return;
    press = null;
    pendingCollapse = false;
    if (dragged) {
      actions.setMoveFrom(-1);
      actions.setMoveTo(-1);
    }
    button.style.cursor = "pointer";
  }

  button.addEventListener("pointerdown", (e) => {
    if (press || e.button !== 0 || !e.isPrimary) return;
    const shift = e.shiftKey;
    const primary = e.metaKey || e.ctrlKey;
    dragged = false;
    pendingCollapse = false;
    if (shift) {
      press = null;
      suppressClick = true;
      actions.rangeSelectRow();
      return;
    }
    if (primary) {
      press = null;
      suppressClick = true;
      actions.toggleSelectRow();
      return;
    }
    suppressClick = false;
    const isTouch = e.pointerType === "touch";
    if (!isTouch) {
      if (!props.selected()) {
        actions.selectRow();
      } else if (props.multiSelected()) {
        pendingCollapse = true;
      }
    } else if (props.selected() && props.multiSelected()) {
      pendingCollapse = true;
    }
    press = {
      id: e.pointerId, y: e.clientY, row: props.rowIndex(),
      localY: e.clientY - button.getBoundingClientRect().top,
      dragAfter: isTouch ? e.timeStamp + 280 : 0
    };
    button.setPointerCapture(e.pointerId);
  });
  // Let a normal swipe scroll the stack. Only a held touch takes over from
  // native panning, before the browser would cancel the captured pointer.
  button.addEventListener("touchmove", (e) => {
    if (press && e.touches.length === 1 && e.timeStamp >= press.dragAfter && e.cancelable) {
      e.preventDefault();
    }
  }, { passive: false });
  button.addEventListener("pointermove", (e) => {
    if (press?.id !== e.pointerId) return;
    if (press.row !== props.rowIndex()) return cancelDrag();
    if (!dragged) {
      if (Math.abs(e.clientY - press.y) < 4) return;
      if (e.timeStamp < press.dragAfter) {
        press.dragAfter = Infinity;
        return;
      }
      pendingCollapse = false;
      select();
      button.style.cursor = "grabbing";
    }
    const position = dragPosition(e.clientY);
    actions.setMovePosition(position * props.rowHeight());
    if (!dragged) {
      dragged = true;
      actions.setMoveFrom(press.row);
    }
    moveTo(Math.round(position), false);
  });
  button.addEventListener("pointerup", (e) => {
    if (press?.id !== e.pointerId) return;
    if (press.row !== props.rowIndex()) return cancelDrag();
    const target = dragged ? Math.round(dragPosition(e.clientY)) : -1;
    press = null;
    button.style.cursor = "pointer";
    if (dragged) {
      pendingCollapse = false;
      actions.setMoveFrom(-1);
      moveTo(target, true);
    }
  });
  button.addEventListener("pointercancel", cancelDrag);
  button.addEventListener("lostpointercapture", cancelDrag);
  button.addEventListener("click", (e) => {
    if (e.shiftKey || e.metaKey || e.ctrlKey || suppressClick) {
      suppressClick = false;
      pendingCollapse = false;
      return;
    }
    if (!e.detail) {
      pendingCollapse = false;
      if (!props.selected() || props.multiSelected()) actions.selectRow();
      return;
    }
    if (!dragged) {
      const shouldCollapse = pendingCollapse && e.detail < 2;
      pendingCollapse = false;
      if (shouldCollapse || !props.selected()) actions.selectRow();
    } else {
      pendingCollapse = false;
    }
  });
  button.addEventListener("dblclick", (e) => {
    if (e.shiftKey || e.metaKey || e.ctrlKey) return;
    if (!dragged) rename();
  });
  button.addEventListener("keydown", (e) => {
    if (e.key === "F2") { e.preventDefault(); select(); rename(); }
    if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
      e.preventDefault();
      const row = props.rowIndex() + (e.key === "ArrowUp" ? -1 : 1);
      if (row >= 0 && row < props.rowCount()) moveTo(row, true);
    }
  });

  function close() {
    if (!editor) return;
    const form = editor;
    editor = null;
    window.removeEventListener("resize", position);
    document.removeEventListener("scroll", position, true);
    form.remove();
    actions.setRenameOpen(false);
  }
  function position() {
    if (!editor) return;
    const r = button.getBoundingClientRect(), { width, height } = editor.getBoundingClientRect();
    const x = Math.min(r.right - width, innerWidth - width - 6);
    const y = r.bottom + height + 10 <= innerHeight ? r.bottom + 4 : r.top - height - 4;
    editor.style.left = Math.max(6, x) + "px";
    editor.style.top = Math.max(6, y) + "px";
  }
  function rename() {
    if (editor) return;
    const form = document.createElement("form");
    form.popover = "auto";
    form.setAttribute("role", "dialog");
    form.setAttribute("aria-label", props.layerNameLabel());
    form.style.cssText = "position:fixed;inset:auto;margin:0;box-sizing:border-box;width:min(230px,calc(100vw - 12px));padding:12px;color:var(--bern-text-primary);background:var(--bern-surface-panel);border:1px solid var(--bern-control-border);border-radius:6px;box-shadow:0 5px 16px #0005;";
    const label = document.createElement("label");
    label.textContent = props.layerNameLabel();
    label.style.cssText = "display:block;font-weight:600;font-size:13px";
    const input = document.createElement("input");
    input.value = props.layerName();
    input.className = "bern-field";
    input.style.cssText = "display:block;width:100%;margin:8px 0 10px;font-weight:400";
    label.append(input);
    const buttons = document.createElement("div");
    buttons.style.cssText = "display:flex;justify-content:flex-end;gap:8px";
    const cancel = document.createElement("button"), save = document.createElement("button");
    cancel.type = "button";
    cancel.className = save.className = "bern-button";
    cancel.textContent = props.cancelText();
    save.textContent = props.saveText();
    save.style.cssText = "background:var(--bern-accent);color:var(--bern-on-accent)";
    cancel.style.height = save.style.height = "28px";
    buttons.append(cancel, save);
    form.append(label, buttons);
    form.addEventListener("beforetoggle", e => { if (e.newState === "closed" && editor === form) close(); });
    form.addEventListener("keydown", e => {
      e.stopPropagation();
      if (e.key === "Escape" && !e.isComposing) { e.preventDefault(); close(); }
    });
    input.addEventListener("input", () => { save.disabled = !input.value.trim(); });
    cancel.addEventListener("click", close);
    form.addEventListener("submit", e => {
      e.preventDefault();
      const name = input.value.trim();
      if (!name) return;
      if (name !== props.layerName()) actions.setLayerName(name);
      close();
    });
    editor = form;
    // The compact panel lives in a modal dialog. Its siblings are inert.
    (host.closest("dialog") ?? document.body).append(form);
    form.showPopover();
    actions.setRenameOpen(true);
    position();
    window.addEventListener("resize", position);
    document.addEventListener("scroll", position, true);
    input.focus();
    input.select();
  }
  let tooltipText = "";
  const syncTooltip = () => {
    const enabled = globalThis.__bernTooltipsEnabled ? globalThis.__bernTooltipsEnabled() : true;
    button.title = enabled ? tooltipText : "";
  };
  globalThis.__bernTooltipListeners?.add(syncTooltip);
  effect(() => {
    button.setAttribute("aria-label", props.layerName());
    button.setAttribute("aria-pressed", props.selected());
    tooltipText = props.layerName() + "\n" + props.hint();
    syncTooltip();
    if (!props.selected()) close();
  });
  onCleanup(() => { globalThis.__bernTooltipListeners?.delete(syncTooltip); cancelDrag(); close(); });
}

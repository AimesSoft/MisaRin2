// C 版笔迹按钮。画布以逻辑像素绘制，按钮负责键盘、焦点和开关语义。
export function mount(context) {
  const row = document.createElement("div");
  row.style.cssText = "display:flex;gap:6px;height:28px";
  const style = document.createElement("style");
  const focusAndTouchStyle = ".misa-streamline:focus-visible{outline:2px solid var(--misa-switch-focus);outline-offset:3px}" +
    "@media(pointer:coarse){.misa-streamline::before{content:'';position:absolute;inset:-8px 0}}";
  style.textContent = focusAndTouchStyle;
  context.host.append(style, row);
  mountSwitch(row, context, false);
  mountSwitch(row, context, true);
}

function mountSwitch(row, {props, actions, theme, effect, onCleanup}, pressure) {
  const width = pressure ? 130 : 106;
  const button = document.createElement("button");
  button.type = "button";
  button.setAttribute("role", "switch");
  button.style.cssText = "display:block;flex:none;position:relative;appearance:none;height:28px;padding:0;margin:0;border:0;border-radius:2px;background:transparent;cursor:pointer;touch-action:manipulation;-webkit-touch-callout:none;user-select:none";
  button.style.width = width + "px";
  const canvas = document.createElement("canvas");
  canvas.style.cssText = "display:block;width:100%;height:100%;pointer-events:none;-webkit-font-smoothing:auto";
  button.append(canvas);
  button.className = "misa-streamline";
  row.append(button);

  const tip = document.createElement("div");
  tip.id = "streamline-tip-" + (++tipSequence);
  tip.setAttribute("role", "tooltip");
  tip.setAttribute("popover", "manual");
  tip.style.cssText = "position:fixed;inset:auto;margin:0;z-index:10000;width:max-content;max-width:min(242px,calc(100vw - 24px));box-sizing:border-box;padding:9px 12px 10px;border:1px solid;border-radius:4px;box-shadow:0 5px 16px #0005";
  const title = document.createElement("strong"), hint = document.createElement("span");
  title.style.cssText = "display:block;font-size:13px;line-height:1.4;font-weight:600;margin-bottom:3px";
  hint.style.cssText = "display:block;font-size:12px;line-height:1.55";
  tip.append(title, hint);
  tip.hidden = true;
  document.body.append(tip);
  button.setAttribute("aria-describedby", tip.id);

  const ctx = canvas.getContext("2d");
  const motion = matchMedia("(prefers-reduced-motion: reduce)");
  let checked, t = 0, frame = 0, caption, status, colors;
  function paint() {
    if (!colors) return;
    const dpr = window.devicePixelRatio || 1;
    const w = Math.round(width * dpr), h = Math.round(28 * dpr);
    if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
    ctx.setTransform(w/width, 0, 0, h/28, 0, 0);
    ctx.clearRect(0, 0, width, 28);
    const pressed = button.matches(":active"), hovered = button.matches(":hover");
    ctx.fillStyle = pressed ? colors.pressed : hovered ? colors.hover : colors.fill;
    ctx.strokeStyle = pressed ? colors.primary : hovered ? colors.secondary : colors.border;
    ctx.beginPath(); ctx.roundRect(.5, .5, width-1, 27, 1.5); ctx.fill(); ctx.stroke();

    ctx.beginPath();
    for (let edge = 0; edge < 2; edge++) {
      for (let i = 0; i <= 56; i++) {
        const u = (edge ? 56-i : i)/56, env = Math.sin(Math.PI*u);
        const x = width-67+38*u;
        const y = pressure ? 17-6*u : 14-3.9*Math.sin(2*Math.PI*u)+2.55*(1-t)*env*Math.sin(9*Math.PI*u);
        const r = pressure ? 1.5*(1-t)+3.5*t*env : .5+1.1*env*(.65+.35*t);
        if (!edge && i === 0) ctx.moveTo(x, y-r);
        else ctx.lineTo(x, edge ? y+r : y-r);
      }
    }
    ctx.closePath();
    ctx.globalAlpha = 0.68 + 0.32*t;
    ctx.fillStyle = colors.primary; ctx.fill();
    ctx.globalAlpha = 1;
    ctx.fillStyle = colors.border; ctx.fillRect(width-24, 5, 1, 18);
    ctx.font = '12px -apple-system,BlinkMacSystemFont,"Segoe UI","PingFang SC","Microsoft YaHei",sans-serif';
    ctx.textBaseline = "middle"; ctx.fillStyle = colors.primary; ctx.textAlign = "left";
    ctx.fillText(caption, 6, 14);
    ctx.textAlign = "center"; ctx.globalAlpha = checked ? 1 : 0.8;
    ctx.fillText(status, width-12, 14);
    ctx.globalAlpha = 1;
  }
  function readTheme() {
    // Bern can mount a detached subtree. Its inherited CSS variables are
    // available at the first layout, before the ResizeObserver paints it.
    const fill = theme.role("fill.subtle");
    if (!fill) { colors = null; return; }
    colors = {
      fill, hover: theme.role("fill.strong"),
      pressed: theme.role("selection.background"), border: theme.border(),
      primary: theme.textPrimary(), secondary: theme.textSecondary(),
    };
    button.style.setProperty("--misa-switch-focus", theme.role("focus.indicator"));
    tip.style.backgroundColor = theme.role("surface.raised");
    tip.style.borderColor = colors.border;
    tip.style.color = colors.primary;
    hint.style.color = colors.secondary;
  }
  effect(() => {
    const on = pressure ? props.virtualPressure() : props.penStreamline();
    readTheme();
    const previous = checked;
    checked = on;
    caption = pressure ? props.pressureCaption() : props.caption();
    status = on ? props.onText() : props.offText();
    title.textContent = pressure ? props.virtualPressureLabel() : props.penStreamlineLabel();
    hint.textContent = pressure ? props.pressureHint() : props.hint();
    button.setAttribute("aria-label", title.textContent);
    button.setAttribute("aria-checked", String(on));
    if (previous === on) { paint(); return; }
    cancelAnimationFrame(frame);
    const from = t, to = Number(on), start = performance.now();
    function advance(now) {
      const u = previous === undefined || motion.matches ? 1 : Math.max(0, Math.min(1, (now-start)/115));
      t = from+(to-from)*(1-(1-u)**3);
      paint();
      if (u < 1) frame = requestAnimationFrame(advance);
    }
    advance(start);
  });

  const listeners = new AbortController();
  const listen = (node, type, fn) => node.addEventListener(type, fn, {signal:listeners.signal});
  let openTimer, closeTimer, holdTimer, held = false, downX, downY;
  function hide() {
    clearTimeout(openTimer); clearTimeout(closeTimer);
    if (tip.matches(":popover-open")) tip.hidePopover();
    tip.hidden = true;
  }
  function show(delay = 0) {
    hide();
    if (globalThis.__bernTooltipsEnabled && !globalThis.__bernTooltipsEnabled()) return;
    openTimer = setTimeout(() => {
      if (!button.isConnected) return;
      if (globalThis.__bernTooltipsEnabled && !globalThis.__bernTooltipsEnabled()) return;
      tip.hidden = false; tip.showPopover();
      const b = button.getBoundingClientRect(), r = tip.getBoundingClientRect();
      tip.style.left = Math.max(8, Math.min(b.left, innerWidth-r.width-8))+"px";
      tip.style.top = Math.max(8, b.bottom+7+r.height < innerHeight-8 ? b.bottom+7 : b.top-r.height-7)+"px";
    }, delay);
  }
  function leave() { clearTimeout(openTimer); closeTimer = setTimeout(hide, 120); }
  const onTooltipToggle = (enabled) => { if (!enabled) hide(); };
  globalThis.__bernTooltipListeners?.add(onTooltipToggle);
  onCleanup(() => { globalThis.__bernTooltipListeners?.delete(onTooltipToggle); hide(); });
  listen(button, "click", e => {
    if (held && e.detail !== 0) { held = false; return; }
    if (pressure) actions.setVirtualPressure(!checked);
    else actions.setPenStreamline(!checked);
  });
  // The canvas binds Space to panning at window scope. Keep activation keys on
  // the focused button so its native Space/Enter click can complete.
  for (const type of ["keydown", "keyup"]) listen(button, type, e => {
    if (e.key === " " || e.key === "Enter") e.stopPropagation();
  });
  listen(button, "focus", () => { if (button.matches(":focus-visible")) show(); });
  listen(button, "blur", leave);
  listen(button, "pointerenter", e => { paint(); if (e.pointerType !== "touch") show(380); });
  listen(button, "pointerleave", e => { paint(); clearTimeout(holdTimer); if (e.pointerType !== "touch" || !held) leave(); });
  listen(button, "pointerdown", e => {
    held = false; paint();
    if (e.pointerType !== "touch") e.preventDefault(); // Preserve canvas focus for Space-to-pan.
    if (e.pointerType === "touch") {
      hide(); downX = e.clientX; downY = e.clientY;
      holdTimer = setTimeout(() => { held = true; show(); }, 480);
    }
  });
  listen(button, "pointermove", e => { if (Math.hypot(e.clientX-downX, e.clientY-downY) > 8) clearTimeout(holdTimer); });
  for (const type of ["pointerup","pointercancel"]) listen(button, type, () => { clearTimeout(holdTimer); paint(); });
  listen(button, "contextmenu", e => e.preventDefault());
  listen(tip, "pointerenter", () => clearTimeout(closeTimer));
  listen(tip, "pointerleave", hide);
  listen(document, "keydown", e => { if (e.key === "Escape") hide(); });
  listen(document, "pointerdown", e => { if (!button.contains(e.target) && !tip.contains(e.target)) hide(); });
  listen(window, "scroll", hide);
  listen(window, "resize", paint);
  // A monitor change can change the backing scale without resizing the window.
  const observer = new ResizeObserver(() => {
    if (!colors) readTheme();
    paint();
  });
  observer.observe(canvas, "devicePixelContentBoxSize" in ResizeObserverEntry.prototype
    ? {box:"device-pixel-content-box"} : undefined);
  onCleanup(() => {
    clearTimeout(holdTimer); hide(); cancelAnimationFrame(frame);
    listeners.abort(); observer.disconnect(); tip.remove();
  });
}
let tipSequence = 0;

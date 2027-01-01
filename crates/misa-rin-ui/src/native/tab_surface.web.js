// Transparent click / double-click rename surface over a document tab label.
// The trailing close button sits outside this surface as a sibling.
export function mount({ host, props, actions, effect, onCleanup }) {
  const button = document.createElement("button");
  button.type = "button";
  button.style.cssText = "display:block;width:100%;height:100%;padding:0;margin:0;border:0;border-radius:0;background:transparent;cursor:pointer;touch-action:pan-x manipulation;user-select:none;-webkit-user-select:none;-webkit-touch-callout:none;";
  host.append(button);

  let editor = null;
  let sawActiveWhileOpen = false;

  const activate = () => {
    if (!props.active()) actions.selectTab();
  };

  button.addEventListener("click", (e) => {
    e.stopPropagation();
    activate();
  });
  button.addEventListener("dblclick", (e) => {
    e.stopPropagation();
    activate();
    rename();
  });
  button.addEventListener("keydown", (e) => {
    if (e.key === "F2") {
      e.preventDefault();
      activate();
      rename();
    }
  });

  function close() {
    if (!editor) return;
    const form = editor;
    editor = null;
    sawActiveWhileOpen = false;
    window.removeEventListener("resize", position);
    document.removeEventListener("scroll", position, true);
    form.remove();
    actions.setRenameOpen(false);
  }

  function position() {
    if (!editor) return;
    const r = button.getBoundingClientRect();
    const { width, height } = editor.getBoundingClientRect();
    const x = Math.min(r.left, innerWidth - width - 6);
    const y = r.bottom + height + 10 <= innerHeight ? r.bottom + 4 : r.top - height - 4;
    editor.style.left = Math.max(6, x) + "px";
    editor.style.top = Math.max(6, y) + "px";
  }

  function rename() {
    if (editor) return;
    sawActiveWhileOpen = Boolean(props.active());
    const form = document.createElement("form");
    form.popover = "auto";
    form.setAttribute("role", "dialog");
    form.setAttribute("aria-label", props.tabTitleLabel());
    form.style.cssText = "position:fixed;inset:auto;margin:0;box-sizing:border-box;width:min(230px,calc(100vw - 12px));padding:12px;color:var(--bern-text-primary);background:var(--bern-surface-panel);border:1px solid var(--bern-control-border);border-radius:6px;box-shadow:0 5px 16px #0005;";
    const label = document.createElement("label");
    label.textContent = props.tabTitleLabel();
    label.style.cssText = "display:block;font-weight:600;font-size:13px";
    const input = document.createElement("input");
    input.value = props.tabTitle();
    input.className = "bern-field";
    input.style.cssText = "display:block;width:100%;margin:8px 0 10px;font-weight:400";
    label.append(input);
    const buttons = document.createElement("div");
    buttons.style.cssText = "display:flex;justify-content:flex-end;gap:8px";
    const cancel = document.createElement("button");
    const save = document.createElement("button");
    cancel.type = "button";
    cancel.className = save.className = "bern-button";
    cancel.textContent = props.cancelText();
    save.textContent = props.saveText();
    save.disabled = !input.value.trim();
    save.style.cssText = "background:var(--bern-accent);color:var(--bern-on-accent)";
    cancel.style.height = save.style.height = "28px";
    buttons.append(cancel, save);
    form.append(label, buttons);
    form.addEventListener("beforetoggle", (e) => {
      if (e.newState === "closed" && editor === form) close();
    });
    form.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.key === "Escape" && !e.isComposing) {
        e.preventDefault();
        close();
      }
    });
    input.addEventListener("input", () => {
      save.disabled = !input.value.trim();
    });
    cancel.addEventListener("click", close);
    form.addEventListener("submit", (e) => {
      e.preventDefault();
      const title = input.value.trim();
      if (!title) return;
      if (title !== props.tabTitle()) actions.setTabTitle(title);
      close();
    });
    editor = form;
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
    void props.tabId();
    const active = Boolean(props.active());
    button.setAttribute("aria-label", props.tabTitle());
    button.setAttribute("aria-pressed", String(active));
    tooltipText = props.tabTitle() + "\n" + props.hint();
    syncTooltip();
    if (editor) {
      if (active) {
        sawActiveWhileOpen = true;
      } else if (sawActiveWhileOpen) {
        close();
      }
    }
  });

  onCleanup(() => {
    globalThis.__bernTooltipListeners?.delete(syncTooltip);
    close();
  });
}

(() => {
  "use strict";

  const invoke = window.__TAURI__?.core?.invoke;
  const prefs = loadPrefs();
  const state = {
    openPop: null,
    syncTheme: prefs.syncTheme !== false,
    barMode: prefs.barMode || "dock",
    barPos: prefs.barPos || "bottom",
    theme: prefs.theme || "liquid-glass",
    iconCache: new Map(),
    iconRequested: new Set(),
    nativeHidden: false,
    lastWinSig: "",
  };

  function loadPrefs() {
    try { return JSON.parse(localStorage.getItem("tb_prefs") || "{}"); }
    catch { return {}; }
  }
  function savePrefs() {
    localStorage.setItem("tb_prefs", JSON.stringify({
      barMode: state.barMode,
      barPos: state.barPos,
      theme: state.theme,
      syncTheme: state.syncTheme,
    }));
  }
  function esc(v) {
    return String(v ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }

  function applyBarVisuals() {
    document.body.classList.toggle("mode-dock", state.barMode === "dock");
    document.body.classList.toggle("mode-full", state.barMode === "full");
    document.body.classList.toggle("pos-bottom", state.barPos === "bottom");
    document.body.classList.toggle("pos-top", state.barPos === "top");
    document.querySelectorAll("[data-barmode]").forEach((b) => b.classList.toggle("active", b.dataset.barmode === state.barMode));
    document.querySelectorAll("[data-barpos]").forEach((b) => b.classList.toggle("active", b.dataset.barpos === state.barPos));
    const syncCb = document.getElementById("tb-sync-theme");
    if (syncCb) syncCb.checked = state.syncTheme;
    window.RustSuiteThemes.apply(state.theme);
  }

  async function selectTheme(themeId, broadcast = true) {
    state.theme = window.RustSuiteThemes.resolveId(themeId);
    window.RustSuiteThemes.apply(state.theme);
    savePrefs();
    if (broadcast && state.syncTheme && invoke) {
      await window.RustSuiteThemes.saveShared(invoke, state.theme);
    }
  }

  async function togglePopover(name) {
    const next = state.openPop === name ? null : name;
    state.openPop = next;
    const layer = document.getElementById("popover-layer");
    const bd = document.getElementById("backdrop-dismiss");
    ["start", "themes", "settings", "calendar"].forEach((k) => {
      document.getElementById(`pop-${k}`)?.classList.toggle("hidden", k !== next);
    });
    layer.classList.toggle("hidden", !next);
    bd.classList.toggle("hidden", !next);
    document.getElementById("btn-start")?.classList.toggle("active", next === "start");
    document.getElementById("btn-themes")?.classList.toggle("active", next === "themes");
    document.getElementById("btn-settings")?.classList.toggle("active", next === "settings");

    if (invoke) {
      await invoke("set_bar_layout", { position: state.barPos, expanded: Boolean(next) }).catch(() => {});
    }
    if (next === "themes") {
      window.RustSuiteThemes.renderGallery(document.getElementById("tb-theme-gallery"), state.theme, (id) => selectTheme(id, true));
    } else if (next === "start") {
      setTimeout(() => document.getElementById("start-run-input")?.focus(), 40);
    } else if (next === "calendar") {
      renderCalendar();
    }
  }

  function closePopovers() {
    if (state.openPop) togglePopover(null);
  }

  function renderClock() {
    const now = new Date();
    const tShort = now.toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit" });
    const tFull = now.toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit", second: "2-digit" });
    const dShort = now.toLocaleDateString("ru-RU", { day: "2-digit", month: "2-digit" });
    document.getElementById("tb-time").textContent = tShort;
    document.getElementById("tb-date").textContent = dShort;
    const big = document.getElementById("cal-big-time");
    if (big) big.textContent = tFull;
    const bigD = document.getElementById("cal-big-date");
    if (bigD) bigD.textContent = now.toLocaleDateString("ru-RU", { weekday: "long", day: "numeric", month: "long", year: "numeric" });
  }

  function renderCalendar() {
    const now = new Date();
    const year = now.getFullYear();
    const month = now.getMonth();
    const today = now.getDate();
    document.getElementById("cal-month-label").textContent = now.toLocaleDateString("ru-RU", { month: "long", year: "numeric" });
    const dows = ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"];
    const first = new Date(year, month, 1);
    const offset = (first.getDay() + 6) % 7;
    const daysInMonth = new Date(year, month + 1, 0).getDate();
    const cells = dows.map((d) => `<div class="cal-dow">${d}</div>`);
    for (let i = 0; i < offset; i++) cells.push('<div class="cal-day empty">.</div>');
    for (let d = 1; d <= daysInMonth; d++) {
      cells.push(`<div class="cal-day ${d === today ? "today" : ""}">${d}</div>`);
    }
    document.getElementById("cal-grid").innerHTML = cells.join("");
  }

  async function requestIcons(wins) {
    if (!invoke) return;
    const batch = [];
    for (const w of wins) {
      const raw = (w.exe_path || "").trim();
      if (!raw) continue;
      const k = raw.toLowerCase();
      if (state.iconCache.has(k) || state.iconRequested.has(k)) continue;
      state.iconRequested.add(k);
      batch.push(raw);
    }
    if (!batch.length) return;
    try {
      const map = await invoke("get_window_icons", { paths: batch });
      for (const [p, url] of Object.entries(map || {})) {
        state.iconCache.set(p.toLowerCase(), url);
      }
      state.lastWinSig = ""; // refresh icons once loaded
    } catch {}
  }

  function renderWindows(wins) {
    const sig = wins.map((w) => `${w.hwnd}:${w.is_active ? 1 : 0}:${w.is_minimized ? 1 : 0}:${w.app_name}:${state.iconCache.has((w.exe_path || "").toLowerCase()) ? 1 : 0}`).join("|");
    if (sig === state.lastWinSig) return;
    state.lastWinSig = sig;
    const listEl = document.getElementById("win-list");
    listEl.innerHTML = wins.slice(0, 14).map((w) => {
      const k = (w.exe_path || "").toLowerCase();
      const ico = state.iconCache.get(k);
      const cls = `win-btn ${w.is_active ? "active" : ""} ${w.is_minimized ? "minimized" : ""}`;
      const icoHtml = ico
        ? `<img class="win-ico" src="${ico}" alt="" />`
        : `<span class="win-ico-fb">${esc((w.app_name || "?").slice(0, 1).toUpperCase())}</span>`;
      return `<button type="button" class="${cls}" data-hwnd="${w.hwnd}" title="${esc(w.title)} (ПКМ — закрыть)">${icoHtml}<span class="win-title">${esc(w.app_name || w.title)}</span></button>`;
    }).join("");
  }

  async function poll() {
    if (!invoke) return;
    try {
      const s = await invoke("get_bar_state");
      document.getElementById("tb-cpu").textContent = `${Math.round(s.cpu_percent)}%`;
      document.getElementById("tb-ram").textContent = `${Math.round(s.ram_percent)}%`;
      document.getElementById("btn-layout").textContent = s.layout || "EN";
      state.nativeHidden = Boolean(s.native_hidden);
      const natBtn = document.getElementById("tb-toggle-native");
      if (natBtn) natBtn.textContent = state.nativeHidden ? "Показать стандартную" : "Скрыть стандартную";
      renderWindows(s.windows || []);
      requestIcons(s.windows || []);
    } catch {}
  }

  async function syncThemeFromDisk() {
    if (!state.syncTheme || !invoke) return;
    const shared = await window.RustSuiteThemes.loadShared(invoke);
    if (shared && shared !== state.theme) {
      state.theme = shared;
      window.RustSuiteThemes.apply(shared);
      savePrefs();
    }
  }

  function bindEvents() {
    document.getElementById("backdrop-dismiss").addEventListener("click", closePopovers);
    document.getElementById("btn-start").addEventListener("click", () => togglePopover("start"));
    document.getElementById("btn-themes").addEventListener("click", () => togglePopover("themes"));
    document.getElementById("btn-settings").addEventListener("click", () => togglePopover("settings"));
    document.getElementById("btn-clock").addEventListener("click", () => togglePopover("calendar"));

    document.getElementById("tb-telemetry").addEventListener("click", () => invoke("launch_app", { app: "taskmgr" }));
    document.getElementById("btn-layout").addEventListener("click", () => invoke("switch_layout").catch(() => {}));
    document.getElementById("btn-desktop").addEventListener("click", () => invoke("send_media_key", { action: "show_desktop" }).catch(() => {}));

    document.querySelectorAll("[data-launch]").forEach((btn) => {
      btn.addEventListener("click", () => {
        invoke("launch_app", { app: btn.dataset.launch }).catch(() => {});
        closePopovers();
      });
    });
    document.querySelectorAll("[data-media]").forEach((btn) => {
      btn.addEventListener("click", () => invoke("send_media_key", { action: btn.dataset.media }).catch(() => {}));
    });

    const winList = document.getElementById("win-list");
    winList.addEventListener("click", (ev) => {
      const btn = ev.target.closest("button[data-hwnd]");
      if (!btn) return;
      invoke("focus_window", { hwnd: Number(btn.dataset.hwnd) }).catch(() => {});
      closePopovers();
    });
    winList.addEventListener("contextmenu", (ev) => {
      const btn = ev.target.closest("button[data-hwnd]");
      if (!btn) return;
      ev.preventDefault();
      invoke("close_window", { hwnd: Number(btn.dataset.hwnd) }).catch(() => {});
      setTimeout(poll, 250);
    });

    document.getElementById("start-run-input").addEventListener("keydown", (ev) => {
      if (ev.key === "Enter") {
        const val = ev.currentTarget.value.trim();
        if (val) {
          invoke("launch_app", { app: val }).catch(() => {});
          ev.currentTarget.value = "";
          closePopovers();
        }
      }
    });
    document.getElementById("start-themes-btn").addEventListener("click", () => togglePopover("themes"));
    document.getElementById("tb-open-themes-2").addEventListener("click", () => togglePopover("themes"));
    document.getElementById("start-lock-btn").addEventListener("click", () => invoke("lock_pc").catch(() => {}));
    document.getElementById("start-exit-btn").addEventListener("click", () => invoke("exit_taskbar"));
    document.getElementById("tb-exit-btn").addEventListener("click", () => invoke("exit_taskbar"));

    document.getElementById("tb-sync-theme").addEventListener("change", (ev) => {
      state.syncTheme = ev.currentTarget.checked;
      savePrefs();
      if (state.syncTheme) window.RustSuiteThemes.saveShared(invoke, state.theme);
    });
    document.querySelectorAll("[data-barmode]").forEach((btn) => {
      btn.addEventListener("click", () => {
        state.barMode = btn.dataset.barmode;
        applyBarVisuals();
        savePrefs();
      });
    });
    document.querySelectorAll("[data-barpos]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        state.barPos = btn.dataset.barpos;
        applyBarVisuals();
        savePrefs();
        await invoke("set_bar_layout", { position: state.barPos, expanded: Boolean(state.openPop) }).catch(() => {});
      });
    });
    document.getElementById("tb-toggle-native").addEventListener("click", async () => {
      const hidden = await invoke("toggle_native_taskbar").catch(() => false);
      state.nativeHidden = Boolean(hidden);
      document.getElementById("tb-toggle-native").textContent = state.nativeHidden ? "Показать стандартную" : "Скрыть стандартную";
    });

    window.addEventListener("keydown", (ev) => {
      if (ev.key === "Escape") closePopovers();
    });
  }

  async function init() {
    applyBarVisuals();
    bindEvents();
    renderClock();
    setInterval(renderClock, 1000);
    await syncThemeFromDisk();
    if (invoke) {
      await invoke("set_bar_layout", { position: state.barPos, expanded: false }).catch(() => {});
    }
    poll();
    setInterval(poll, 1000);
    setInterval(syncThemeFromDisk, 2500);
  }

  document.addEventListener("DOMContentLoaded", init);
})();

(() => {
  "use strict";

  const invoke = window.__TAURI__?.core?.invoke;

  const ICONS = {
    taskmgr: { cls: "ico-cyan", svg: '<svg viewBox="0 0 24 24" fill="none"><polyline points="2.5,14 6.5,14 9.5,5.5 14.5,18.5 17.5,11 21.5,11" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/></svg>' },
    explorer: { cls: "ico-amber", svg: '<svg viewBox="0 0 24 24" fill="none"><path d="M3 6.5A2 2 0 0 1 5 4.5h4.2l1.8 2H19a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-11z" fill="currentColor" fill-opacity="0.22" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/></svg>' },
    taskbar: { cls: "ico-blue", svg: '<svg viewBox="0 0 24 24" fill="none"><rect x="3" y="4.5" width="18" height="15" rx="2.5" stroke="currentColor" stroke-width="1.8"/><line x1="3" y1="15" x2="21" y2="15" stroke="currentColor" stroke-width="1.8"/></svg>' },
    harness: { cls: "ico-violet", svg: '<svg viewBox="0 0 24 24" fill="none"><path d="M13 2L4.5 13H11l-1 9 8.5-11H12l1-9z" fill="currentColor" fill-opacity="0.22" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/></svg>' },
    remote: { cls: "ico-emerald", svg: '<svg viewBox="0 0 24 24" fill="none"><rect x="7" y="2.5" width="10" height="19" rx="2.5" stroke="currentColor" stroke-width="1.8"/><circle cx="12" cy="18" r="1" fill="currentColor"/></svg>' },
    android: { cls: "ico-rose", svg: '<svg viewBox="0 0 24 24" fill="none"><path d="M6 11v6a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2v-6H6z" fill="currentColor" fill-opacity="0.22" stroke="currentColor" stroke-width="1.7"/><path d="M7 11a5 5 0 0 1 10 0M9 5l1 2M15 5l-1 2" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>' },
  };

  const state = {
    apps: [],
    theme: "liquid-glass",
    autostart: false,
    hist: [],
    histIdx: -1,
  };

  function esc(v) {
    return String(v ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  }

  function applyTheme(id) {
    state.theme = id;
    window.RustSuiteThemes.apply(id);
    if (invoke) {
      invoke("set_window_theme", { isLight: document.body.classList.contains("is-light") }).catch(() => {});
    }
  }

  function logConsole(kind, text) {
    const out = document.getElementById("console-out");
    const div = document.createElement("div");
    div.className = kind === "cmd" ? "c-line-cmd" : kind === "err" ? "c-line-err" : "c-line-ok";
    div.textContent = text;
    out.appendChild(div);
    out.scrollTop = out.scrollHeight;
  }

  function renderApps() {
    const q = (document.getElementById("hub-search").value || "").trim().toLowerCase();
    const grid = document.getElementById("app-grid");
    const filtered = state.apps.filter(
      (a) => !q || a.name.toLowerCase().includes(q) || a.desc.toLowerCase().includes(q) || a.id.includes(q)
    );
    grid.innerHTML = filtered.map((a) => {
      const ico = ICONS[a.id] || ICONS.taskmgr;
      let statusCls = "app-status";
      let statusTxt = a.found ? "○ Не запущено" : "✕ Файл не найден";
      if (a.is_apk) {
        statusCls += a.found ? " run" : " missing";
        statusTxt = a.found ? "● APK готов к установке" : "✕ APK не найден";
      } else if (a.running) {
        statusCls += " run";
        statusTxt = `● Запущено · PID ${a.pid} · ${a.mem_mb} МБ`;
      } else if (!a.found) {
        statusCls += " missing";
      }

      const actions = a.is_apk
        ? `<button type="button" class="btn-primary" data-launch="${esc(a.id)}">Открыть папку APK</button>`
        : a.running
          ? `<button type="button" class="btn-secondary" data-launch="${esc(a.id)}">Ещё окно</button><button type="button" class="btn-danger" data-stop="${esc(a.id)}">Остановить</button>`
          : `<button type="button" class="btn-primary" data-launch="${esc(a.id)}">Открыть</button>`;

      return `<article class="app-card">
        <div class="app-card-top">
          <div class="app-icon ${ico.cls}">${ico.svg}</div>
          <div class="app-title-wrap">
            <div class="app-title-row">
              <strong>${esc(a.name)}</strong>
              <span class="cat-tag">${esc(a.category)}</span>
            </div>
            <div class="${statusCls}">${esc(statusTxt)}</div>
          </div>
        </div>
        <p class="app-desc">${esc(a.desc)}</p>
        <div class="app-foot">${actions}</div>
      </article>`;
    }).join("");
  }

  async function refreshStatus() {
    if (!invoke) return;
    try {
      state.apps = await invoke("get_suite_status");
      renderApps();
    } catch {}
  }

  async function refreshAutostart() {
    if (!invoke) return;
    try {
      state.autostart = await invoke("get_autostart");
      const btn = document.getElementById("autostart-btn");
      btn.textContent = state.autostart ? "Автозапуск: вкл" : "Автозапуск: выкл";
      btn.classList.toggle("active", state.autostart);
    } catch {}
  }

  async function runCmd(raw) {
    const cmd = String(raw || "").trim();
    if (!cmd) return;
    if (cmd.toLowerCase() === "clear") {
      document.getElementById("console-out").innerHTML = "";
      return;
    }
    logConsole("cmd", `suite> ${cmd}`);
    try {
      const res = await invoke("run_console_command", { input: cmd });
      if (res.output) logConsole(res.ok ? "ok" : "err", res.output);
      if (res.theme_changed) applyTheme(res.theme_changed);
      setTimeout(refreshStatus, 450);
    } catch (err) {
      logConsole("err", String(err));
    }
  }

  function bindEvents() {
    document.getElementById("hub-search").addEventListener("input", renderApps);
    document.getElementById("app-grid").addEventListener("click", async (ev) => {
      const l = ev.target.closest("[data-launch]");
      if (l) {
        try {
          const msg = await invoke("launch_suite_app", { id: l.dataset.launch });
          logConsole("ok", msg);
          setTimeout(refreshStatus, 500);
        } catch (err) {
          logConsole("err", String(err));
        }
        return;
      }
      const s = ev.target.closest("[data-stop]");
      if (s) {
        try {
          const msg = await invoke("stop_suite_app", { id: s.dataset.stop });
          logConsole("ok", msg);
          setTimeout(refreshStatus, 400);
        } catch (err) {
          logConsole("err", String(err));
        }
      }
    });

    document.getElementById("launch-all-btn").addEventListener("click", () => runCmd("open all"));
    document.getElementById("stop-all-btn").addEventListener("click", () => runCmd("stop all"));
    document.getElementById("open-folder-btn").addEventListener("click", () => invoke("open_install_folder").catch(() => {}));
    document.getElementById("autostart-btn").addEventListener("click", async () => {
      try {
        await invoke("set_autostart", { enabled: !state.autostart });
        await refreshAutostart();
        logConsole("ok", state.autostart ? "Автозапуск Hub включён." : "Автозапуск Hub выключен.");
      } catch (err) {
        logConsole("err", String(err));
      }
    });

    document.querySelectorAll("[data-cmd]").forEach((btn) => {
      btn.addEventListener("click", () => runCmd(btn.dataset.cmd));
    });

    const inp = document.getElementById("console-input");
    inp.addEventListener("keydown", (ev) => {
      if (ev.key === "Enter") {
        const val = inp.value.trim();
        if (!val) return;
        state.hist.push(val);
        state.histIdx = state.hist.length;
        inp.value = "";
        runCmd(val);
      } else if (ev.key === "ArrowUp" && state.histIdx > 0) {
        state.histIdx--;
        inp.value = state.hist[state.histIdx];
      } else if (ev.key === "ArrowDown") {
        state.histIdx = Math.min(state.hist.length, state.histIdx + 1);
        inp.value = state.hist[state.histIdx] || "";
      }
    });

    document.getElementById("open-themes-btn").addEventListener("click", () => {
      window.RustSuiteThemes.renderGallery(document.getElementById("hub-theme-gallery"), state.theme, (id) => {
        applyTheme(id);
        window.RustSuiteThemes.saveShared(invoke, id);
      });
      document.getElementById("themes-modal").classList.remove("hidden");
    });
    document.getElementById("themes-close").addEventListener("click", () => document.getElementById("themes-modal").classList.add("hidden"));
    document.getElementById("themes-modal").addEventListener("click", (ev) => {
      if (ev.target.id === "themes-modal") ev.currentTarget.classList.add("hidden");
    });

    window.addEventListener("keydown", (ev) => {
      if (ev.ctrlKey && ev.key.toLowerCase() === "k") {
        ev.preventDefault();
        document.getElementById("hub-search").focus();
      }
    });
  }

  async function init() {
    if (!invoke) return;
    const shared = await window.RustSuiteThemes.loadShared(invoke);
    applyTheme(shared || "liquid-glass");
    bindEvents();
    logConsole("ok", "Rust Suite Hub готов. Введите help для списка команд консоли.");
    await refreshStatus();
    await refreshAutostart();
    setInterval(refreshStatus, 2500);
    setInterval(async () => {
      const st = await window.RustSuiteThemes.loadShared(invoke);
      if (st && st !== state.theme) applyTheme(st);
    }, 3000);
  }

  document.addEventListener("DOMContentLoaded", init);
})();

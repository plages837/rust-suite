(() => {
  "use strict";

  const invoke = window.__TAURI__?.core?.invoke;
  const listen = window.__TAURI__?.event?.listen;

  const state = {
    info: null,
    theme: "liquid-glass",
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

  function renderLogs(logs) {
    const el = document.getElementById("log-list");
    if (!logs || !logs.length) {
      el.innerHTML = '<div class="muted" style="padding:10px">Пока нет входящих команд. Отсканируйте QR-код на телефоне или подключитесь через Kotlin-приложение.</div>';
      return;
    }
    el.innerHTML = logs.map((l) => `
      <div class="log-row ${l.ok ? "" : "err"}">
        <div class="log-left">
          <span class="log-act">${esc(l.action)}</span>
          <span class="log-det" title="${esc(l.detail)}">${esc(l.detail)}</span>
        </div>
        <span class="log-meta">${esc(l.client_ip)} · ${esc(l.time)}</span>
      </div>
    `).join("");
  }

  function renderInfo(info) {
    state.info = info;
    const badge = document.getElementById("srv-badge");
    badge.textContent = info.running ? "● Работает" : "○ Остановлен";
    badge.className = `status-pill ${info.running ? "online" : "offline"}`;
    document.getElementById("toggle-srv-btn").textContent = info.running ? "Остановить" : "Запустить";
    document.getElementById("qr-svg").innerHTML = info.qr_svg || "QR недоступен";
    document.getElementById("lan-url").textContent = info.url;
    document.getElementById("pin-code").textContent = info.pin;
    if (document.activeElement?.id !== "port-input") {
      document.getElementById("port-input").value = info.port;
    }
    document.getElementById("pc-name").textContent = info.hostname;
    document.getElementById("m-cpu").textContent = `${Math.round(info.cpu_percent)}%`;
    document.getElementById("m-ram").textContent = `${Math.round(info.ram_percent)}%`;
    document.getElementById("m-ram-sub").textContent = `${info.ram_used_gb} / ${info.ram_total_gb} ГБ`;
    document.getElementById("m-apps").textContent = String(info.apps_count);

    const apkEl = document.getElementById("apk-status");
    if (info.apk_exists) {
      apkEl.className = "apk-note ready";
      apkEl.textContent = `✓ Kotlin APK готов (${info.apk_size_mb} МБ) — доступен для скачивания по QR-ссылке (/download/app.apk)`;
    } else {
      apkEl.className = "apk-note";
      apkEl.textContent = "Android APK пока не найден. Веб-панель на телефоне уже работает!";
    }
    renderLogs(info.logs);
  }

  async function refresh() {
    if (!invoke) return;
    try {
      const info = await invoke("get_remote_info");
      renderInfo(info);
    } catch {}
  }

  function bindEvents() {
    document.getElementById("copy-url-btn").addEventListener("click", (ev) => {
      if (!state.info) return;
      navigator.clipboard?.writeText(state.info.url);
      ev.currentTarget.textContent = "Готово";
      setTimeout(() => { ev.currentTarget.textContent = "Копировать"; }, 1200);
    });
    document.getElementById("copy-pin-btn").addEventListener("click", (ev) => {
      if (!state.info) return;
      navigator.clipboard?.writeText(state.info.pin);
      ev.currentTarget.textContent = "Готово";
      setTimeout(() => { ev.currentTarget.textContent = "Копировать"; }, 1200);
    });
    document.getElementById("regen-pin-btn").addEventListener("click", async () => {
      await invoke("regenerate_pin");
      refresh();
    });
    document.getElementById("toggle-srv-btn").addEventListener("click", async () => {
      const next = !(state.info?.running);
      await invoke("toggle_server", { enable: next });
      setTimeout(refresh, 250);
    });
    document.getElementById("save-port-btn").addEventListener("click", async () => {
      const p = Number(document.getElementById("port-input").value) || 8765;
      try {
        await invoke("update_port", { port: p });
        setTimeout(refresh, 550);
      } catch (err) {
        alert(String(err));
      }
    });
    document.getElementById("firewall-btn").addEventListener("click", async () => {
      try {
        await invoke("open_firewall_rule");
      } catch (err) {
        alert(String(err));
      }
    });
    document.getElementById("apk-folder-btn").addEventListener("click", () => invoke("open_apk_folder").catch(() => {}));
    document.getElementById("clear-logs-btn").addEventListener("click", async () => {
      await invoke("clear_logs");
      refresh();
    });
    document.getElementById("open-themes-btn").addEventListener("click", () => {
      window.RustSuiteThemes.renderGallery(document.getElementById("rr-theme-gallery"), state.theme, (id) => {
        applyTheme(id);
        window.RustSuiteThemes.saveShared(invoke, id);
      });
      document.getElementById("themes-modal").classList.remove("hidden");
    });
    document.getElementById("themes-close").addEventListener("click", () => {
      document.getElementById("themes-modal").classList.add("hidden");
    });
    document.getElementById("themes-modal").addEventListener("click", (ev) => {
      if (ev.target.id === "themes-modal") ev.currentTarget.classList.add("hidden");
    });
  }

  async function init() {
    if (!invoke) return;
    const shared = await window.RustSuiteThemes.loadShared(invoke);
    applyTheme(shared || "liquid-glass");
    bindEvents();
    if (listen) {
      await listen("remote-log", () => refresh());
    }
    await refresh();
    setInterval(refresh, 2000);
    setInterval(async () => {
      const st = await window.RustSuiteThemes.loadShared(invoke);
      if (st && st !== state.theme) applyTheme(st);
    }, 3000);
  }

  document.addEventListener("DOMContentLoaded", init);
})();

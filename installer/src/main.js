(() => {
  "use strict";

  const invoke = window.__TAURI__?.core?.invoke;
  const listen = window.__TAURI__?.event?.listen;

  let meta = null;
  let installedDir = "";

  function setStep(n) {
    document.querySelectorAll(".step-pane").forEach((p, idx) => p.classList.toggle("active", idx === n));
    document.querySelectorAll("[data-step-ind]").forEach((li) => {
      const i = Number(li.dataset.stepInd);
      li.classList.toggle("active", i === n);
      li.classList.toggle("done", i < n);
    });
  }

  function esc(v) {
    return String(v ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  }

  function renderComponents() {
    if (!meta) return;
    const list = document.getElementById("comp-list");
    list.innerHTML = meta.components.map((c) => `
      <label class="comp-row">
        <input type="checkbox" data-comp-id="${esc(c.id)}" checked ${c.required ? "disabled" : ""} />
        <div class="comp-info">
          <strong>${esc(c.name)}${c.required ? " (обязательно)" : ""}</strong>
          <span>${esc(c.desc)}</span>
        </div>
        <span class="comp-size">${c.size_mb.toFixed(1)} МБ</span>
      </label>
    `).join("");
  }

  function logInstall(text) {
    const el = document.getElementById("install-log");
    el.textContent += (el.textContent ? "\n" : "") + text;
    el.scrollTop = el.scrollHeight;
  }

  async function runInstall() {
    const installDir = document.getElementById("install-dir-input").value.trim();
    const selectedIds = [];
    document.querySelectorAll("[data-comp-id]").forEach((chk) => {
      if (chk.checked) selectedIds.push(chk.dataset.compId);
    });
    const opts = {
      install_dir: installDir,
      selected_ids: selectedIds,
      desktop_shortcut: document.getElementById("opt-desktop").checked,
      start_menu: document.getElementById("opt-menu").checked,
      autostart: document.getElementById("opt-auto").checked,
    };

    setStep(2);
    document.getElementById("install-log").textContent = "";
    logInstall("Начинаем установку в: " + installDir);

    try {
      const summary = await invoke("run_installation", { opts });
      installedDir = summary.install_dir;
      document.getElementById("done-summary").textContent =
        `Установлено компонентов: ${summary.installed_count} (${summary.total_mb} МБ) в папку ${summary.install_dir}`;
      setStep(3);
    } catch (err) {
      logInstall("ОШИБКА: " + String(err));
      document.getElementById("prog-step-lbl").textContent = "Ошибка установки: " + String(err);
    }
  }

  async function init() {
    if (!invoke) return;
    meta = await invoke("get_installer_meta");
    document.getElementById("setup-ver").textContent = `v${meta.version} · Setup`;
    document.getElementById("install-dir-input").value = meta.default_dir;
    renderComponents();

    if (listen) {
      await listen("install-progress", (ev) => {
        const p = ev.payload;
        document.getElementById("prog-fill").style.width = `${p.percent}%`;
        document.getElementById("prog-pct").textContent = `${p.percent}%`;
        document.getElementById("prog-step-lbl").textContent = p.step;
        document.getElementById("prog-file").textContent = p.file || "";
        logInstall(`[${p.percent}%] ${p.step}`);
      });
    }

    document.getElementById("to-step-1").addEventListener("click", () => setStep(1));
    document.getElementById("back-to-0").addEventListener("click", () => setStep(0));
    document.getElementById("browse-dir-btn").addEventListener("click", async () => {
      const picked = await invoke("pick_install_dir", { initial: document.getElementById("install-dir-input").value });
      if (picked) document.getElementById("install-dir-input").value = picked;
    });
    document.getElementById("start-install-btn").addEventListener("click", runInstall);
    document.getElementById("finish-launch-btn").addEventListener("click", async () => {
      await invoke("launch_installed_hub", { dir: installedDir }).catch(() => {});
      window.close();
    });
    document.getElementById("finish-folder-btn").addEventListener("click", () => {
      invoke("open_folder", { dir: installedDir }).catch(() => {});
    });
    document.getElementById("finish-close-btn").addEventListener("click", () => window.close());
  }

  document.addEventListener("DOMContentLoaded", init);
})();

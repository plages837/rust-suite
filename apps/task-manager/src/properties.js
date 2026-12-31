window.TMProperties = (() => {
  "use strict";

  const PRIORITY_OPTIONS = [
    ["realtime", "Реального времени"],
    ["high", "Высокий"],
    ["above_normal", "Выше среднего"],
    ["normal", "Обычный"],
    ["below_normal", "Ниже среднего"],
    ["idle", "Низкий"],
  ];

  const INSP_TAB_ORDER = ["general", "memory", "modules", "control"];

  const state = {
    pid: null,
    activeTab: "general",
    slideDir: "",
    data: null,
    moduleFilter: "",
    api: null,
  };

  function esc(v) {
    return String(v ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function fmtDate(unixSecs) {
    if (!unixSecs) return "—";
    try {
      return new Date(unixSecs * 1000).toLocaleString("ru-RU");
    } catch {
      return "—";
    }
  }

  function fmtBytes(bytes) {
    if (bytes === null || bytes === undefined) return "—";
    if (bytes >= 1024 ** 3) return `${(bytes / 1024 ** 3).toFixed(2)} ГБ`;
    if (bytes >= 1024 ** 2) return `${(bytes / 1024 ** 2).toFixed(2)} МБ`;
    if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} КБ`;
    return `${bytes} Б`;
  }

  function fmtSecs(secs) {
    if (!secs) return "0.00 с";
    if (secs >= 3600) {
      const h = Math.floor(secs / 3600);
      const m = Math.floor((secs % 3600) / 60);
      const s = Math.floor(secs % 60);
      return `${h}ч ${String(m).padStart(2, "0")}м ${String(s).padStart(2, "0")}с`;
    }
    return `${secs.toFixed(2)} с`;
  }

  function updateInspTabPill() {
    const pill = document.getElementById("insp-tab-indicator");
    const active = document.querySelector(".insp-tab.active");
    if (!pill || !active) return;
    pill.style.width = `${Math.max(24, active.offsetWidth - 20)}px`;
    pill.style.transform = `translateX(${active.offsetLeft + 10}px)`;
  }

  function init(api) {
    state.api = api;
    document.getElementById("prop-close-btn").addEventListener("click", close);
    document.getElementById("props-modal").addEventListener("click", (ev) => {
      if (ev.target.id === "props-modal") close();
    });
    document.querySelectorAll(".insp-tab").forEach((btn) => {
      btn.addEventListener("click", () => {
        const nextTab = btn.dataset.itab;
        const prevIdx = INSP_TAB_ORDER.indexOf(state.activeTab);
        const nextIdx = INSP_TAB_ORDER.indexOf(nextTab);
        state.slideDir = nextIdx > prevIdx ? "insp-slide-right" : nextIdx < prevIdx ? "insp-slide-left" : "";
        state.activeTab = nextTab;
        document.querySelectorAll(".insp-tab").forEach((b) =>
          b.classList.toggle("active", b.dataset.itab === state.activeTab)
        );
        requestAnimationFrame(updateInspTabPill);
        renderBody();
      });
    });

    document.getElementById("prop-open-dir").addEventListener("click", () => {
      if (state.data?.exe_path) api.openFileLocation(state.data.exe_path);
    });
    document.getElementById("prop-win-native").addEventListener("click", () => {
      if (state.data?.exe_path) api.openWindowsProperties(state.data.exe_path);
    });
    document.getElementById("prop-copy-path").addEventListener("click", () => {
      if (state.data?.exe_path) api.copyText(state.data.exe_path, "Путь скопирован");
    });
    document.getElementById("prop-refresh").addEventListener("click", () => {
      if (state.pid !== null) load(state.pid);
    });
  }

  async function open(pid) {
    state.pid = pid;
    state.activeTab = "general";
    state.slideDir = "";
    state.moduleFilter = "";
    document.querySelectorAll(".insp-tab").forEach((b) =>
      b.classList.toggle("active", b.dataset.itab === "general")
    );
    document.getElementById("props-modal").classList.remove("hidden", "closing");
    requestAnimationFrame(updateInspTabPill);
    await load(pid);
  }

  function close() {
    const modal = document.getElementById("props-modal");
    state.pid = null;
    state.data = null;
    if (document.body.classList.contains("reduced-motion")) {
      modal.classList.add("hidden");
      return;
    }
    modal.classList.add("closing");
    setTimeout(() => {
      modal.classList.add("hidden");
      modal.classList.remove("closing");
    }, 160);
  }

  function isOpen() {
    return !document.getElementById("props-modal").classList.contains("hidden");
  }

  async function load(pid) {
    const body = document.getElementById("prop-body");
    body.innerHTML = '<div class="empty-row">Сбор данных из Windows API...</div>';
    try {
      const data = await state.api.invoke("get_process_properties", { pid });
      state.data = data;
      const avatar = document.getElementById("prop-avatar");
      const iconUrl = state.api.getIcon ? state.api.getIcon(data.exe_path) : null;
      if (iconUrl) {
        avatar.innerHTML = `<img src="${iconUrl}" alt="" />`;
      } else {
        avatar.innerHTML =
          '<svg viewBox="0 0 20 20" fill="none" style="width:20px;height:20px"><rect x="3" y="3.5" width="14" height="13" rx="2" stroke="currentColor" stroke-width="1.4"/><line x1="3" y1="7.5" x2="17" y2="7.5" stroke="currentColor" stroke-width="1.3"/></svg>';
      }
      document.getElementById("prop-title").textContent = data.name;
      document.getElementById("prop-arch-chip").textContent = data.arch || "—";
      const elevChip = document.getElementById("prop-elev-chip");
      elevChip.textContent =
        data.elevated === true ? "Администратор" : data.elevated === false ? "Обычные права" : "";
      document.getElementById("prop-subtitle").textContent =
        `PID: ${data.pid}  ·  Родитель: ${data.parent_name} (${data.ppid})  ·  Пользователь: ${data.user || "—"}`;
      document.getElementById("prop-open-dir").disabled = !data.exe_path;
      document.getElementById("prop-win-native").disabled = !data.exe_path;
      document.getElementById("prop-copy-path").disabled = !data.exe_path;
      renderBody();
    } catch (err) {
      body.innerHTML = `<div class="empty-row">Ошибка получения свойств: ${esc(err)}</div>`;
    }
  }

  function renderBody() {
    const body = document.getElementById("prop-body");
    const d = state.data;
    if (!d) return;

    body.classList.remove("insp-animate", "insp-slide-right", "insp-slide-left");
    void body.offsetWidth;
    if (!document.body.classList.contains("reduced-motion")) {
      body.classList.add(state.slideDir || "insp-animate");
    }

    if (state.activeTab === "general") {
      body.innerHTML = `
        <div class="prop-section">
          <h4>Сведения о процессе</h4>
          <div class="prop-grid">
            <div class="prop-kv wide"><span class="prop-k">Путь к образу</span><span class="prop-v mono">${esc(d.exe_path || "Недоступно (защищённый процесс)")}</span></div>
            <div class="prop-kv wide"><span class="prop-k">Рабочий каталог</span><span class="prop-v mono">${esc(d.directory || "—")}</span></div>
            <div class="prop-kv"><span class="prop-k">Пользователь</span><span class="prop-v">${esc(d.user || "—")}</span></div>
            <div class="prop-kv"><span class="prop-k">Архитектура / Приоритет</span><span class="prop-v">${esc(d.arch || "—")} · ${esc(d.priority_label)}</span></div>
            <div class="prop-kv"><span class="prop-k">Время запуска</span><span class="prop-v">${fmtDate(d.creation_unix_secs)}</span></div>
            <div class="prop-kv"><span class="prop-k">Потоки / Дескрипторы</span><span class="prop-v">${d.threads} / ${d.handles}</span></div>
            <div class="prop-kv"><span class="prop-k">Время ЦП (Ядро / Польз.)</span><span class="prop-v">${fmtSecs(d.kernel_secs)} / ${fmtSecs(d.user_secs)}</span></div>
            <div class="prop-kv"><span class="prop-k">Родительский процесс</span><span class="prop-v">${esc(d.parent_name)} (PID: ${d.ppid})</span></div>
          </div>
        </div>
        <div class="prop-section">
          <h4>Метаданные файла и версия (Version Info)</h4>
          <div class="prop-grid">
            <div class="prop-kv"><span class="prop-k">Описание файла</span><span class="prop-v">${esc(d.file_description || "—")}</span></div>
            <div class="prop-kv"><span class="prop-k">Издатель / Компания</span><span class="prop-v">${esc(d.company_name || "—")}</span></div>
            <div class="prop-kv"><span class="prop-k">Продукт</span><span class="prop-v">${esc(d.product_name || "—")}</span></div>
            <div class="prop-kv"><span class="prop-k">Версия файла / продукта</span><span class="prop-v">${esc(d.file_version || "—")} / ${esc(d.product_version || "—")}</span></div>
            <div class="prop-kv"><span class="prop-k">Исходное имя</span><span class="prop-v mono">${esc(d.original_filename || "—")}</span></div>
            <div class="prop-kv"><span class="prop-k">Размер файла</span><span class="prop-v">${fmtBytes(d.file_size_bytes)}</span></div>
            <div class="prop-kv"><span class="prop-k">Создан</span><span class="prop-v">${fmtDate(d.file_created_unix)}</span></div>
            <div class="prop-kv"><span class="prop-k">Изменён</span><span class="prop-v">${fmtDate(d.file_modified_unix)}</span></div>
            <div class="prop-kv wide"><span class="prop-k">Атрибуты</span><span class="prop-v">${esc(d.file_attributes?.length ? d.file_attributes.join(", ") : "Обычный файл")}</span></div>
            <div class="prop-kv wide"><span class="prop-k">Авторские права</span><span class="prop-v">${esc(d.legal_copyright || "—")}</span></div>
            <div class="prop-kv wide">
              <span class="prop-k">Хэш SHA-256 и безопасность</span>
              <div style="display:flex;gap:8px;align-items:center;flex-wrap:wrap;margin-top:4px">
                <button id="prop-sha256-btn" class="btn-secondary sm" type="button" ${d.exe_path ? "" : "disabled"}>Вычислить SHA-256</button>
                <button id="prop-vt-btn" class="btn-secondary sm" type="button" disabled>Проверить на VirusTotal</button>
                <span id="prop-sha256-val" class="prop-v mono" style="font-size:11px;color:var(--text-secondary)"></span>
              </div>
            </div>
          </div>
        </div>
      `;
      let computedSha = "";
      const shaBtn = document.getElementById("prop-sha256-btn");
      const vtBtn = document.getElementById("prop-vt-btn");
      const shaVal = document.getElementById("prop-sha256-val");
      if (shaBtn) {
        shaBtn.addEventListener("click", async () => {
          shaBtn.disabled = true;
          shaVal.textContent = "Вычисление...";
          try {
            computedSha = await state.api.invoke("compute_process_sha256", { path: d.exe_path });
            shaVal.textContent = computedSha;
            vtBtn.disabled = false;
          } catch (err) {
            shaVal.textContent = String(err);
          } finally {
            shaBtn.disabled = false;
          }
        });
      }
      if (vtBtn) {
        vtBtn.addEventListener("click", () => {
          if (computedSha) {
            state.api.invoke("open_url", { url: `https://www.virustotal.com/gui/file/${computedSha}` });
          }
        });
      }
      return;
    }

    if (state.activeTab === "memory") {
      body.innerHTML = `
        <div class="prop-metrics-row">
          <div class="prop-metric-box"><span>Рабочий набор</span><strong>${d.working_set_mb.toFixed(1)} МБ</strong></div>
          <div class="prop-metric-box"><span>Пик раб. набора</span><strong>${d.peak_working_set_mb.toFixed(1)} МБ</strong></div>
          <div class="prop-metric-box"><span>Частная память</span><strong>${d.private_mb.toFixed(1)} МБ</strong></div>
          <div class="prop-metric-box"><span>Файл подкачки</span><strong>${d.pagefile_mb.toFixed(1)} МБ</strong></div>
        </div>
        <div class="prop-section">
          <h4>Пулы ядра и ошибки страниц</h4>
          <div class="prop-grid">
            <div class="prop-kv"><span class="prop-k">Выгружаемый пул</span><span class="prop-v">${d.paged_pool_kb.toFixed(0)} КБ</span></div>
            <div class="prop-kv"><span class="prop-k">Невыгружаемый пул</span><span class="prop-v">${d.nonpaged_pool_kb.toFixed(0)} КБ</span></div>
            <div class="prop-kv"><span class="prop-k">Ошибки страниц (Page Faults)</span><span class="prop-v">${d.page_faults.toLocaleString("ru-RU")}</span></div>
            <div class="prop-kv"><span class="prop-k">Открытые дескрипторы</span><span class="prop-v">${d.handles.toLocaleString("ru-RU")}</span></div>
            <div class="prop-kv"><span class="prop-k">GDI объекты</span><span class="prop-v">${(d.gdi_objects ?? 0).toLocaleString("ru-RU")}</span></div>
            <div class="prop-kv"><span class="prop-k">USER объекты</span><span class="prop-v">${(d.user_objects ?? 0).toLocaleString("ru-RU")}</span></div>
          </div>
        </div>
        <div class="prop-section">
          <h4>Операции ввода-вывода (GetProcessIoCounters)</h4>
          <div class="prop-grid">
            <div class="prop-kv"><span class="prop-k">Операций чтения</span><span class="prop-v">${d.io_read_ops.toLocaleString("ru-RU")}</span></div>
            <div class="prop-kv"><span class="prop-k">Прочитано байт</span><span class="prop-v">${fmtBytes(d.io_read_bytes)}</span></div>
            <div class="prop-kv"><span class="prop-k">Операций записи</span><span class="prop-v">${d.io_write_ops.toLocaleString("ru-RU")}</span></div>
            <div class="prop-kv"><span class="prop-k">Записано байт</span><span class="prop-v">${fmtBytes(d.io_write_bytes)}</span></div>
            <div class="prop-kv"><span class="prop-k">Прочих операций</span><span class="prop-v">${d.io_other_ops.toLocaleString("ru-RU")}</span></div>
            <div class="prop-kv"><span class="prop-k">Прочий объём</span><span class="prop-v">${fmtBytes(d.io_other_bytes)}</span></div>
          </div>
        </div>
      `;
      return;
    }

    if (state.activeTab === "modules") {
      const q = state.moduleFilter.trim().toLowerCase();
      const filtered = q
        ? d.modules.filter((m) => m.name.toLowerCase().includes(q) || m.path.toLowerCase().includes(q))
        : d.modules;

      body.innerHTML = `
        <div style="display:flex;gap:8px;align-items:center">
          <input id="mod-filter-input" class="text-input" style="margin:0;flex:1" placeholder="Фильтр модулей DLL..." value="${esc(state.moduleFilter)}" />
          <span class="view-badge">${filtered.length} из ${d.modules.length}</span>
        </div>
        <div class="table-card" style="min-height:280px">
          <div class="table-scroll">
            <table class="data-table">
              <thead>
                <tr>
                  <th style="width:180px">Модуль</th>
                  <th style="width:130px">Базовый адрес</th>
                  <th class="num" style="width:90px">Размер</th>
                  <th>Путь</th>
                </tr>
              </thead>
              <tbody>
                ${
                  filtered.length
                    ? filtered
                        .map(
                          (m) => `<tr>
                            <td class="name-cell" title="${esc(m.name)}">${esc(m.name)}</td>
                            <td class="pid-cell" style="font-family:Consolas,monospace;font-size:11px">${esc(m.base_addr_hex)}</td>
                            <td class="num">${m.size_kb.toLocaleString("ru-RU")} КБ</td>
                            <td class="path-cell" title="${esc(m.path)}">${esc(m.path)}</td>
                          </tr>`
                        )
                        .join("")
                    : `<tr><td colspan="4" class="empty-row">${
                        d.modules.length
                          ? "Нет совпадений по фильтру"
                          : "Список модулей недоступен (защищённый процесс или недостаточно прав)"
                      }</td></tr>`
                }
              </tbody>
            </table>
          </div>
        </div>
      `;
      const input = document.getElementById("mod-filter-input");
      if (input) {
        input.addEventListener("input", () => {
          state.moduleFilter = input.value;
          const pos = input.selectionStart;
          renderBody();
          const next = document.getElementById("mod-filter-input");
          if (next) {
            next.focus();
            next.setSelectionRange(pos, pos);
          }
        });
      }
      return;
    }

    if (state.activeTab === "control") {
      const coreCount = Math.min(32, Math.max(1, d.logical_cores || 1));
      const mask = BigInt(d.affinity_mask || 0);
      const sysMask = BigInt(d.system_affinity_mask || 0);
      let coresHtml = "";
      for (let i = 0; i < coreCount; i++) {
        const bit = 1n << BigInt(i);
        const enabled = (sysMask & bit) !== 0n || sysMask === 0n;
        const checked = (mask & bit) !== 0n;
        coresHtml += `<label class="aff-item"><input type="checkbox" data-core="${i}" ${checked ? "checked" : ""} ${enabled ? "" : "disabled"} /> ЦП ${i}</label>`;
      }

      body.innerHTML = `
        <div class="prop-section">
          <h4>Быстрое управление процессом</h4>
          <div class="ctrl-actions-grid">
            <select id="prop-priority-sel" class="select-input">
              ${PRIORITY_OPTIONS.map(
                ([k, label]) =>
                  `<option value="${k}" ${d.priority_key === k ? "selected" : ""}>${label}</option>`
              ).join("")}
            </select>
            <button id="prop-priority-apply" class="btn-secondary" type="button">Задать приоритет</button>
            <button id="prop-eco-btn" class="btn-secondary" type="button">Эко-режим</button>
            <button id="prop-suspend-btn" class="btn-secondary" type="button">Приостановить</button>
            <button id="prop-resume-btn" class="btn-secondary" type="button">Возобновить</button>
            <button id="prop-dump-btn" class="btn-secondary" type="button">Дамп (.dmp)</button>
            <button id="prop-kill-tree-btn" class="btn-danger" type="button">Завершить дерево</button>
          </div>
        </div>
        <div class="prop-section">
          <h4>Сходство процессоров (SetProcessAffinityMask)</h4>
          <div class="affinity-grid" id="prop-aff-grid" style="margin-bottom:10px">${coresHtml}</div>
          <button id="prop-aff-save" class="btn-primary" type="button">Применить маску ядер</button>
        </div>
        <div class="prop-section">
          <h4>Окна процесса (${d.windows.length})</h4>
          ${
            d.windows.length
              ? d.windows
                  .map(
                    (w) =>
                      `<div class="user-proc-row"><span>${esc(w.title)}</span><span>${esc(w.hwnd_hex)} · ${w.visible ? "Видимо" : "Скрыто"}</span></div>`
                  )
                  .join("")
              : '<span style="color:var(--text-muted);font-size:12px">У процесса нет окон с заголовками</span>'
          }
        </div>
        <div class="prop-section">
          <h4>Потоки процесса (${(d.threads_list || []).length}${d.threads > 128 ? ` из ${d.threads}` : ""})</h4>
          ${
            d.threads_list?.length
              ? `<div class="table-card" style="max-height:200px"><div class="table-scroll"><table class="data-table"><thead><tr><th>TID</th><th class="num">Базовый приоритет</th></tr></thead><tbody>${d.threads_list
                  .map(
                    (t) =>
                      `<tr><td class="pid-cell">${t.tid}</td><td class="num">${t.base_priority}</td></tr>`
                  )
                  .join("")}</tbody></table></div></div>`
              : '<span style="color:var(--text-muted);font-size:12px">Список потоков недоступен</span>'
          }
        </div>
      `;

      document.getElementById("prop-priority-apply").addEventListener("click", async () => {
        const val = document.getElementById("prop-priority-sel").value;
        await state.api.setPriority(d.pid, d.name, val);
        load(d.pid);
      });
      document.getElementById("prop-eco-btn").addEventListener("click", async () => {
        await state.api.toggleEco(d.pid, d.name, true);
        load(d.pid);
      });
      document.getElementById("prop-suspend-btn").addEventListener("click", async () => {
        await state.api.suspend(d.pid, d.name, true);
      });
      document.getElementById("prop-resume-btn").addEventListener("click", async () => {
        await state.api.suspend(d.pid, d.name, false);
      });
      document.getElementById("prop-dump-btn").addEventListener("click", async () => {
        await state.api.createDump(d.pid, d.name);
      });
      document.getElementById("prop-kill-tree-btn").addEventListener("click", async () => {
        await state.api.killTree(d.pid, d.name);
        close();
      });
      document.getElementById("prop-aff-save").addEventListener("click", async () => {
        let newMask = 0n;
        document.querySelectorAll("#prop-aff-grid input[data-core]").forEach((cb) => {
          if (cb.checked) newMask |= 1n << BigInt(cb.dataset.core);
        });
        await state.api.setAffinity(d.pid, d.name, Number(newMask));
        load(d.pid);
      });
    }
  }

  return { init, open, close, isOpen };
})();

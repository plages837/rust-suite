(() => {
  "use strict";

  const HISTORY_LEN = 60;
  const invoke = window.__TAURI__?.core?.invoke;

  const settings = loadSettings();

  const state = {
    activeTab: settings.defaultTab,
    perfSub: "cpu",
    cpuPerCore: false,
    groupProcesses: true,
    treeView: false,
    pollMs: settings.pollMs,
    timerId: null,
    inFlight: false,
    snapshot: null,
    services: [],
    startupItems: [],
    netConnections: [],
    searchQuery: "",
    selectedPid: null,
    selectedService: null,
    selectedStartup: null,
    contextPid: null,
    hoveringTable: false,
    orderLocked: false,
    ctrlHeld: false,
    renderedProcOrder: [],
    renderedDetOrder: [],
    sort: {
      proc: { key: "name", dir: "asc" },
      det: { key: "name", dir: "asc" },
    },
    cpuHistory: new Array(HISTORY_LEN).fill(0),
    ramHistory: new Array(HISTORY_LEN).fill(0),
    netRxHistory: new Array(HISTORY_LEN).fill(0),
    netTxHistory: new Array(HISTORY_LEN).fill(0),
    coreHistories: [],
    defaultTaskMgr: { is_default: false, current_debugger: "", exe_path: "", is_elevated: false },
    prevChartSnap: null,
    iconCache: new Map(),
    iconRequested: new Set(),
    iconFetchBusy: false,
    alertTimer: null,
    affinityTarget: null,
    pendingKill: null,
  };

  function loadSettings() {
    const sysReduced = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches || false;
    try {
      const s = JSON.parse(localStorage.getItem("tm_settings") || "{}");
      return {
        defaultTab: s.defaultTab || "processes",
        pollMs: Number.isFinite(s.pollMs) ? s.pollMs : 1000,
        confirmKill: s.confirmKill !== false,
        alwaysOnTop: Boolean(s.alwaysOnTop),
        compact: Boolean(s.compact),
        theme: s.theme || "matte",
        accent: s.accent || "cyan",
        slimSidebar: Boolean(s.slimSidebar),
        animProfile: s.animProfile || "strict",
        reducedMotion: typeof s.reducedMotion === "boolean" ? s.reducedMotion : sysReduced,
      };
    } catch {
      return {
        defaultTab: "processes",
        pollMs: 1000,
        confirmKill: true,
        alwaysOnTop: false,
        compact: false,
        theme: "matte",
        accent: "cyan",
        slimSidebar: false,
        animProfile: "strict",
        reducedMotion: sysReduced,
      };
    }
  }

  function saveSettings() {
    localStorage.setItem("tm_settings", JSON.stringify(settings));
  }

  function esc(v) {
    return String(v ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function fmtMb(v) {
    return v.toLocaleString("ru-RU", { minimumFractionDigits: 1, maximumFractionDigits: 1 });
  }

  function fmtUptime(secs) {
    const d = Math.floor(secs / 86400);
    const h = Math.floor((secs % 86400) / 3600);
    const m = Math.floor((secs % 3600) / 60);
    const s = secs % 60;
    const hms = `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
    return d > 0 ? `${d} дн. ${hms}` : hms;
  }

  function showAlert(msg, kind = "error", ms = 5500) {
    if (state.alertTimer) clearTimeout(state.alertTimer);
    const banner = document.getElementById("alert-banner");
    document.getElementById("alert-text").textContent = msg;
    banner.classList.remove("hidden", "success");
    if (kind === "success") banner.classList.add("success");
    if (ms > 0) {
      state.alertTimer = setTimeout(() => banner.classList.add("hidden"), ms);
    }
  }

  async function copyText(text, label = "Скопировано") {
    try {
      await navigator.clipboard.writeText(String(text));
      showAlert(label, "success", 2500);
    } catch {
      showAlert("Не удалось скопировать в буфер обмена", "error", 3500);
    }
  }

  const TAB_ORDER = ["processes", "performance", "details", "services", "startup", "users", "settings"];
  const PERF_ORDER = ["cpu", "ram", "disks", "gpu", "network"];
  const CRITICAL_PROCS = new Set(["csrss.exe", "wininit.exe", "lsass.exe", "smss.exe", "services.exe", "winlogon.exe", "system"]);

  const SVG_CAT_ICONS = {
    app: '<svg viewBox="0 0 16 16" fill="none" class="proc-svg-ico app" aria-hidden="true"{ATTR}><rect x="2" y="2.5" width="12" height="11" rx="1.6" stroke="currentColor" stroke-width="1.25"/><line x1="2" y1="5.8" x2="14" y2="5.8" stroke="currentColor" stroke-width="1.15"/></svg>',
    background: '<svg viewBox="0 0 16 16" fill="none" class="proc-svg-ico" aria-hidden="true"{ATTR}><path d="M8 2.2l5.2 2.8L8 7.8 2.8 5 8 2.2zM2.8 8.2L8 11l5.2-2.8M2.8 11.2L8 14l5.2-2.8" stroke="currentColor" stroke-width="1.15" stroke-linejoin="round"/></svg>',
    system: '<svg viewBox="0 0 16 16" fill="none" class="proc-svg-ico" aria-hidden="true"{ATTR}><rect x="4.5" y="4.5" width="7" height="7" rx="1" stroke="currentColor" stroke-width="1.2"/><path d="M6.5 2v2.5M9.5 2v2.5M6.5 11.5V14M9.5 11.5V14M2 6.5h2.5M2 9.5h2.5M11.5 6.5H14M11.5 9.5H14" stroke="currentColor" stroke-width="1.1" stroke-linecap="round"/></svg>',
  };

  function iconKey(exePath) {
    return (exePath || "").trim().toLowerCase();
  }

  function getCachedIcon(exePath) {
    const k = iconKey(exePath);
    if (!k) return null;
    return state.iconCache.get(k) || null;
  }

  function renderProcIcon(exePath, category = "background") {
    const k = iconKey(exePath);
    const cached = k ? state.iconCache.get(k) : null;
    const attr = k ? ` data-icon-path="${esc(k)}"` : "";
    if (cached) {
      return `<img class="proc-icon"${attr} src="${cached}" alt="" decoding="async" />`;
    }
    const tpl = SVG_CAT_ICONS[category] || SVG_CAT_ICONS.background;
    return tpl.replace("{ATTR}", attr);
  }

  function applyLoadedProcIcons(updatedKeys) {
    if (!updatedKeys.length) return;
    const keySet = new Set(updatedKeys);
    document.querySelectorAll("#proc-tbody [data-icon-path], #det-tbody [data-icon-path]").forEach((el) => {
      if (el.tagName === "IMG") return;
      const k = el.dataset.iconPath;
      if (!keySet.has(k)) return;
      const url = state.iconCache.get(k);
      if (!url) return;
      const img = document.createElement("img");
      img.className = "proc-icon proc-icon-swap";
      img.dataset.iconPath = k;
      img.src = url;
      img.alt = "";
      img.decoding = "async";
      el.replaceWith(img);
    });
  }

  async function requestMissingIcons(procs) {
    if (!invoke || state.iconFetchBusy || !Array.isArray(procs)) return;
    const batch = [];
    const batchKeys = new Set();
    let hasMore = false;
    for (const p of procs) {
      const raw = (p.exe_path || "").trim();
      if (!raw) continue;
      const k = raw.toLowerCase();
      if (state.iconCache.has(k) || state.iconRequested.has(k) || batchKeys.has(k)) continue;
      if (batch.length >= 40) {
        hasMore = true;
        break;
      }
      batchKeys.add(k);
      batch.push(raw);
    }
    if (!batch.length) return;
    state.iconFetchBusy = true;
    batchKeys.forEach((k) => state.iconRequested.add(k));
    try {
      const map = await invoke("get_process_icons", { paths: batch });
      const updated = [];
      for (const [rawPath, url] of Object.entries(map || {})) {
        const k = iconKey(rawPath);
        if (k && url) {
          state.iconCache.set(k, url);
          updated.push(k);
        }
      }
      // Mark misses as null so we don't re-query protected/iconless executables endlessly
      for (const k of batchKeys) {
        if (!state.iconCache.has(k)) state.iconCache.set(k, null);
      }
      applyLoadedProcIcons(updated);
    } catch {
      // Allow retry later on transient error
    } finally {
      state.iconFetchBusy = false;
      if (hasMore && state.snapshot?.processes) {
        setTimeout(() => requestMissingIcons(state.snapshot.processes), 80);
      }
    }
  }

  function isOrderFrozen() {
    return state.hoveringTable || state.orderLocked || state.ctrlHeld;
  }

  function findProc(pid) {
    return (state.snapshot?.processes ?? []).find((p) => p.pid === pid) || null;
  }

  function updateNavPill() {
    const pill = document.getElementById("nav-pill-indicator");
    const activeBtn = document.querySelector(".nav-btn.active");
    if (!pill || !activeBtn) return;
    const h = Math.max(14, activeBtn.offsetHeight - 14);
    const y = activeBtn.offsetTop + 7;
    pill.style.height = `${h}px`;
    pill.style.transform = `translateY(${y}px)`;
  }

  async function loadDefaultTaskMgrStatus() {
    if (!invoke) return;
    try {
      const st = await invoke("get_default_taskmgr_status");
      state.defaultTaskMgr = st;
      const badge = document.getElementById("def-tm-badge");
      const pathEl = document.getElementById("def-tm-path");
      const toggleBtn = document.getElementById("def-tm-toggle-btn");
      const adminBtn = document.getElementById("def-tm-admin-btn");

      pathEl.textContent = st.exe_path || "—";
      badge.classList.remove("ok", "warn");
      if (st.is_default) {
        badge.textContent = "Активен по умолчанию";
        badge.classList.add("ok");
        toggleBtn.textContent = "Вернуть стандартный Windows";
        toggleBtn.className = "btn-secondary";
      } else if (st.current_debugger) {
        badge.textContent = "Заменён другой программой";
        badge.classList.add("warn");
        toggleBtn.textContent = "Сделать основным";
        toggleBtn.className = "btn-primary";
      } else {
        badge.textContent = "Используется стандартный Windows";
        toggleBtn.textContent = "Сделать основным";
        toggleBtn.className = "btn-primary";
      }
      adminBtn.classList.toggle("hidden", Boolean(st.is_elevated));
    } catch (err) {
      showAlert(`Ошибка проверки системного Диспетчера задач: ${err}`);
    }
  }

  function switchTab(tabName) {
    const prevIdx = TAB_ORDER.indexOf(state.activeTab);
    const nextIdx = TAB_ORDER.indexOf(tabName);
    const dirClass = nextIdx > prevIdx ? "enter-down" : nextIdx < prevIdx ? "enter-up" : "";

    state.activeTab = tabName;
    document.querySelectorAll(".nav-btn").forEach((b) => {
      const on = b.dataset.tab === tabName;
      b.classList.toggle("active", on);
      b.setAttribute("aria-selected", String(on));
    });
    document.querySelectorAll(".tab-panel").forEach((p) => {
      const isTarget = p.id === `tab-${tabName}`;
      p.classList.remove("enter-down", "enter-up");
      if (isTarget) {
        p.classList.add("active");
        if (dirClass && !document.body.classList.contains("reduced-motion")) {
          void p.offsetWidth;
          p.classList.add(dirClass);
        }
      } else {
        p.classList.remove("active");
      }
    });

    requestAnimationFrame(updateNavPill);
    if (tabName === "performance") requestAnimationFrame(() => drawPerfCharts());
    if (tabName === "services") loadServices();
    if (tabName === "startup") loadStartupItems();
    if (tabName === "users") renderUsers();
    if (tabName === "settings") loadDefaultTaskMgrStatus();
    renderCurrentTable();
  }

  function switchPerfSub(sub) {
    const prevIdx = PERF_ORDER.indexOf(state.perfSub);
    const nextIdx = PERF_ORDER.indexOf(sub);
    const dirClass = nextIdx > prevIdx ? "enter-down" : nextIdx < prevIdx ? "enter-up" : "";

    state.perfSub = sub;
    document.querySelectorAll(".perf-sub-btn").forEach((b) =>
      b.classList.toggle("active", b.dataset.perf === sub)
    );
    document.querySelectorAll(".perf-view").forEach((v) => {
      const isTarget = v.id === `perf-view-${sub}`;
      v.classList.remove("enter-down", "enter-up");
      if (isTarget) {
        v.classList.add("active");
        if (dirClass && !document.body.classList.contains("reduced-motion")) {
          void v.offsetWidth;
          v.classList.add(dirClass);
        }
      } else {
        v.classList.remove("active");
      }
    });
    requestAnimationFrame(drawPerfCharts);
    if (sub === "network" && !state.netConnections.length) loadPorts();
  }

  function restartPollingTimer() {
    if (state.timerId) {
      clearInterval(state.timerId);
      state.timerId = null;
    }
    const label = document.getElementById("speed-label");
    if (state.pollMs === 0) {
      label.textContent = "Пауза";
      return;
    }
    label.textContent = state.pollMs === 500 ? "0.5 с" : state.pollMs === 3000 ? "3 с" : "1 с";
    state.timerId = setInterval(fetchSnapshot, state.pollMs);
  }

  function getFilteredSorted(tableKey) {
    const procs = state.snapshot?.processes ?? [];
    const q = state.searchQuery.trim().toLowerCase();
    const list = q
      ? procs.filter(
          (p) =>
            p.name.toLowerCase().includes(q) ||
            String(p.pid).includes(q) ||
            (p.user || "").toLowerCase().includes(q) ||
            (p.exe_path || "").toLowerCase().includes(q)
        )
      : procs.slice();

    const { key, dir } = state.sort[tableKey];
    const mult = dir === "asc" ? 1 : -1;
    list.sort((a, b) => {
      const av = a[key];
      const bv = b[key];
      if (typeof av === "string" || typeof bv === "string") {
        const c = String(av || "").localeCompare(String(bv || ""), "ru", { sensitivity: "base" });
        return c !== 0 ? c * mult : a.pid - b.pid;
      }
      const d = (av || 0) - (bv || 0);
      return d !== 0 ? d * mult : a.pid - b.pid;
    });
    return list;
  }

  function buildTreeOrder(procs) {
    const byPid = new Map(procs.map((p) => [p.pid, p]));
    const children = new Map();
    for (const p of procs) {
      const parent = byPid.has(p.ppid) && p.ppid !== p.pid ? p.ppid : -1;
      if (!children.has(parent)) children.set(parent, []);
      children.get(parent).push(p);
    }
    const out = [];
    const visited = new Set();
    const walk = (parentKey, depth) => {
      const kids = children.get(parentKey) || [];
      for (const p of kids) {
        if (visited.has(p.pid)) continue;
        visited.add(p.pid);
        out.push({ proc: p, depth });
        walk(p.pid, Math.min(depth + 1, 8));
      }
    };
    walk(-1, 0);
    return out;
  }

  function updateActionButtons() {
    const proc = state.selectedPid !== null ? findProc(state.selectedPid) : null;
    const has = Boolean(proc);
    document.getElementById("proc-props-btn").disabled = !has;
    document.getElementById("proc-eco-btn").disabled = !has;
    document.getElementById("proc-suspend-btn").disabled = !has;
    document.getElementById("kill-btn").disabled = !has;
    if (proc) {
      document.getElementById("proc-suspend-btn").textContent = proc.suspended ? "Пуск" : "Пауза";
      document.getElementById("proc-eco-btn").textContent = proc.efficiency ? "Обычный" : "Эко-режим";
    }
    document.getElementById("det-props-btn").disabled = !has;
    document.getElementById("det-affinity-btn").disabled = !has;
    document.getElementById("det-dump-btn").disabled = !has;
    document.getElementById("det-kill-btn").disabled = !has;
  }

  function statusHtml(p) {
    const cls = p.suspended ? "paused" : p.efficiency ? "eco" : "";
    return `<span class="status-inline ${cls}"><span class="st-dot"></span>${esc(p.status)}</span>`;
  }

  function patchProcRowsInPlace(tbody, procsByPid) {
    let patched = 0;
    tbody.querySelectorAll("tr[data-pid]").forEach((tr) => {
      const p = procsByPid.get(Number(tr.dataset.pid));
      if (!p) return;
      patched++;
      tr.classList.toggle("selected", p.pid === state.selectedPid);
      const tds = tr.children;
      if (tds.length >= 6) {
        tds[2].innerHTML = statusHtml(p);
        const prevCpu = parseFloat(tr.dataset.cpu || "0");
        const cpuCell = tds[3];
        const cpuCls = p.cpu_percent >= 25 ? "cpu-high" : p.cpu_percent >= 5 ? "cpu-med" : "";
        const bumped = p.cpu_percent - prevCpu >= 3 && !document.body.classList.contains("reduced-motion");
        cpuCell.textContent = `${p.cpu_percent.toFixed(1)}%`;
        cpuCell.className = `num ${cpuCls}`;
        if (bumped) {
          void cpuCell.offsetWidth;
          cpuCell.classList.add("val-bump");
        }
        tr.dataset.cpu = String(p.cpu_percent);
        tds[4].textContent = String(p.threads);
        tds[5].textContent = fmtMb(p.mem_mb);
      }
    });
    return patched > 0;
  }

  function renderProcessesTable(forceRebuild = false) {
    const total = state.snapshot?.total_processes ?? 0;
    const list = getFilteredSorted("proc");
    if (state.selectedPid !== null && !findProc(state.selectedPid)) {
      state.selectedPid = null;
    }
    updateActionButtons();
    document.getElementById("proc-count").textContent = state.searchQuery.trim()
      ? `${list.length} / ${total}`
      : String(total);

    const scrollEl = document.getElementById("proc-scroll");
    const tbody = document.getElementById("proc-tbody");

    if (!list.length) {
      state.renderedProcOrder = [];
      tbody.innerHTML = '<tr><td colspan="6" class="empty-row">Процессы не найдены</td></tr>';
      return;
    }

    const procsByPid = new Map(list.map((p) => [p.pid, p]));
    const existingRows = tbody.querySelectorAll("tr[data-pid]");

    // If order is frozen (hover / lock / Ctrl), NEVER jump rows — just patch values in-place!
    if (!forceRebuild && isOrderFrozen() && existingRows.length > 0 && !state.searchQuery.trim()) {
      patchProcRowsInPlace(tbody, procsByPid);
      return;
    }

    const nextOrder = list.map((p) => p.pid);
    const sameOrder =
      !forceRebuild &&
      nextOrder.length === state.renderedProcOrder.length &&
      nextOrder.every((pid, i) => pid === state.renderedProcOrder[i]) &&
      existingRows.length === nextOrder.length;

    if (sameOrder) {
      patchProcRowsInPlace(tbody, procsByPid);
      return;
    }

    state.renderedProcOrder = nextOrder;
    const prevScroll = scrollEl.scrollTop;

    const rowHtml = (p) => {
      const sel = p.pid === state.selectedPid ? "selected" : "";
      const cpuCls = p.cpu_percent >= 25 ? "cpu-high" : p.cpu_percent >= 5 ? "cpu-med" : "";
      return (
        `<tr data-pid="${p.pid}" data-cpu="${p.cpu_percent}" class="${sel}">` +
        `<td class="pid-cell">${p.pid}</td>` +
        `<td class="name-cell" title="${esc(p.exe_path || p.name)}"><div class="name-flex"><span class="name-left">${renderProcIcon(p.exe_path, p.category)}<span class="name-text">${esc(p.name)}</span></span><button type="button" class="row-prop-btn" data-open-prop="${p.pid}" title="Свойства ${esc(p.name)}"><svg viewBox="0 0 16 16" fill="none" style="width:12px;height:12px"><circle cx="8" cy="8" r="5.5" stroke="currentColor" stroke-width="1.3"/><path d="M8 7.2v3.3M8 5v.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg></button></div></td>` +
        `<td>${statusHtml(p)}</td>` +
        `<td class="num ${cpuCls}">${p.cpu_percent.toFixed(1)}%</td>` +
        `<td class="num">${p.threads}</td>` +
        `<td class="num">${fmtMb(p.mem_mb)}</td>` +
        `</tr>`
      );
    };

    if (state.groupProcesses && !state.searchQuery.trim()) {
      const apps = list.filter((p) => p.category === "app");
      const bg = list.filter((p) => p.category === "background");
      const sys = list.filter((p) => p.category === "system");
      const parts = [];
      if (apps.length) {
        parts.push(`<tr class="group-header"><td colspan="6">Приложения (${apps.length})</td></tr>`);
        parts.push(...apps.map(rowHtml));
      }
      if (bg.length) {
        parts.push(`<tr class="group-header"><td colspan="6">Фоновые процессы (${bg.length})</td></tr>`);
        parts.push(...bg.map(rowHtml));
      }
      if (sys.length) {
        parts.push(`<tr class="group-header"><td colspan="6">Системные процессы (${sys.length})</td></tr>`);
        parts.push(...sys.map(rowHtml));
      }
      tbody.innerHTML = parts.join("");
    } else {
      tbody.innerHTML = list.map(rowHtml).join("");
    }

    scrollEl.scrollTop = prevScroll;
  }

  function patchDetRowsInPlace(tbody, procsByPid) {
    tbody.querySelectorAll("tr[data-pid]").forEach((tr) => {
      const p = procsByPid.get(Number(tr.dataset.pid));
      if (!p) return;
      tr.classList.toggle("selected", p.pid === state.selectedPid);
      const tds = tr.children;
      if (tds.length >= 12) {
        tds[3].textContent = p.status;
        tds[6].textContent = p.priority_label;
        tds[7].textContent = `${p.cpu_percent.toFixed(1)}%`;
        tds[7].className = `num ${p.cpu_percent >= 25 ? "cpu-high" : p.cpu_percent >= 5 ? "cpu-med" : ""}`;
        tds[8].textContent = fmtMb(p.mem_mb);
        tds[9].textContent = fmtMb(p.private_mb);
        tds[10].textContent = String(p.handles);
        tds[11].textContent = String(p.threads);
      }
    });
  }

  function renderDetailsTable(forceRebuild = false) {
    const total = state.snapshot?.total_processes ?? 0;
    const list = getFilteredSorted("det");
    if (state.selectedPid !== null && !findProc(state.selectedPid)) {
      state.selectedPid = null;
    }
    updateActionButtons();
    document.getElementById("det-count").textContent = state.searchQuery.trim()
      ? `${list.length} / ${total}`
      : String(total);

    const scrollEl = document.getElementById("det-scroll");
    const tbody = document.getElementById("det-tbody");

    if (!list.length) {
      state.renderedDetOrder = [];
      tbody.innerHTML = '<tr><td colspan="13" class="empty-row">Процессы не найдены</td></tr>';
      return;
    }

    const procsByPid = new Map(list.map((p) => [p.pid, p]));
    const existingRows = tbody.querySelectorAll("tr[data-pid]");

    if (!forceRebuild && isOrderFrozen() && existingRows.length > 0 && !state.searchQuery.trim()) {
      patchDetRowsInPlace(tbody, procsByPid);
      return;
    }

    const ordered = state.treeView && !state.searchQuery.trim()
      ? buildTreeOrder(list)
      : list.map((proc) => ({ proc, depth: 0 }));

    const nextOrder = ordered.map((o) => o.proc.pid);
    const sameOrder =
      !forceRebuild &&
      nextOrder.length === state.renderedDetOrder.length &&
      nextOrder.every((pid, i) => pid === state.renderedDetOrder[i]) &&
      existingRows.length === nextOrder.length;

    if (sameOrder) {
      patchDetRowsInPlace(tbody, procsByPid);
      return;
    }

    state.renderedDetOrder = nextOrder;
    const prevScroll = scrollEl.scrollTop;

    tbody.innerHTML = ordered
      .map(({ proc: p, depth }) => {
        const sel = p.pid === state.selectedPid ? "selected" : "";
        const cpuCls = p.cpu_percent >= 25 ? "cpu-high" : p.cpu_percent >= 5 ? "cpu-med" : "";
        const indent = depth > 0 ? `style="padding-left:${11 + depth * 14}px"` : "";
        const prefix = depth > 0 ? "└ " : "";
        return (
          `<tr data-pid="${p.pid}" data-cpu="${p.cpu_percent}" class="${sel}">` +
          `<td class="name-cell" ${indent} title="${esc(p.name)}"><span class="name-left">${prefix ? `<span>${prefix}</span>` : ""}${renderProcIcon(p.exe_path, p.category)}<span class="name-text">${esc(p.name)}</span></span></td>` +
          `<td class="num pid-cell">${p.pid}</td>` +
          `<td class="num pid-cell">${p.ppid}</td>` +
          `<td>${esc(p.status)}</td>` +
          `<td title="${esc(p.user)}">${esc(p.user || "—")}</td>` +
          `<td>${esc(p.arch || "—")}</td>` +
          `<td>${esc(p.priority_label)}</td>` +
          `<td class="num ${cpuCls}">${p.cpu_percent.toFixed(1)}%</td>` +
          `<td class="num">${fmtMb(p.mem_mb)}</td>` +
          `<td class="num">${fmtMb(p.private_mb)}</td>` +
          `<td class="num">${p.handles}</td>` +
          `<td class="num">${p.threads}</td>` +
          `<td class="path-cell" title="${esc(p.exe_path)}">${esc(p.exe_path || "—")}</td>` +
          `</tr>`
        );
      })
      .join("");

    scrollEl.scrollTop = prevScroll;
  }

  function renderCurrentTable(forceRebuild = false) {
    if (state.activeTab === "processes") renderProcessesTable(forceRebuild);
    else if (state.activeTab === "details") renderDetailsTable(forceRebuild);
    else if (state.activeTab === "services") renderServicesTable();
    else if (state.activeTab === "startup") renderStartupTable();
    else if (state.activeTab === "users") renderUsers();
  }

  function renderMetrics() {
    const s = state.snapshot;
    if (!s) return;

    const elevBadge = document.getElementById("elev-badge");
    const elevText = document.getElementById("elev-text");
    const adminBtn = document.getElementById("admin-restart-btn");
    elevBadge.classList.toggle("admin", s.is_elevated);
    elevText.textContent = s.is_elevated ? "Администратор" : "Обычный режим";
    adminBtn.classList.toggle("hidden", s.is_elevated);

    document.getElementById("top-cpu-val").textContent = `${s.cpu_percent.toFixed(0)}%`;
    document.getElementById("top-ram-val").textContent = `${s.ram.percent.toFixed(0)}%`;
    const shortRate = (kbps) => kbps >= 1000 ? `${(kbps / 1000).toFixed(1)} М` : `${kbps.toFixed(0)} К`;
    document.getElementById("top-net-val").textContent =
      `↓ ${shortRate(s.net_total_rx_kbps)} · ↑ ${shortRate(s.net_total_tx_kbps)}`;

    document.getElementById("sub-cpu-val").textContent = `${s.cpu_percent.toFixed(1)}%`;
    document.getElementById("sub-ram-val").textContent = `${s.ram.used_gb.toFixed(1)}/${s.ram.total_gb.toFixed(1)} ГБ`;
    document.getElementById("sub-disk-val").textContent = `${s.disks.length} диск(ов)`;
    document.getElementById("sub-net-val").textContent = window.TMCharts.formatNetRate(s.net_total_rx_kbps + s.net_total_tx_kbps);

    document.getElementById("perf-cpu-val").textContent = `${s.cpu_percent.toFixed(1)}%`;
    document.getElementById("perf-cpu-brand").textContent = s.cpu_brand;
    document.getElementById("perf-cpu-cores").textContent = String(s.logical_cores);
    document.getElementById("perf-proc-total").textContent = String(s.total_processes);
    document.getElementById("perf-threads-total").textContent = String(s.total_threads);
    document.getElementById("perf-handles-total").textContent = s.kernel_perf.handle_count.toLocaleString("ru-RU");
    document.getElementById("perf-uptime").textContent = fmtUptime(s.uptime_secs);

    document.getElementById("perf-ram-percent").textContent = `${s.ram.percent.toFixed(1)}%`;
    document.getElementById("perf-ram-used").textContent = `${s.ram.used_gb.toFixed(2)} ГБ`;
    document.getElementById("perf-ram-avail").textContent = `${s.ram.avail_gb.toFixed(2)} ГБ`;
    document.getElementById("perf-ram-total").textContent = `${s.ram.total_gb.toFixed(2)} ГБ`;
    document.getElementById("perf-ram-commit").textContent =
      `${s.kernel_perf.commit_used_gb.toFixed(1)} / ${s.kernel_perf.commit_limit_gb.toFixed(1)} ГБ`;
    document.getElementById("perf-ram-cache").textContent = `${s.kernel_perf.cached_gb.toFixed(2)} ГБ`;
    document.getElementById("perf-ram-paged").textContent = `${s.kernel_perf.paged_pool_mb.toFixed(0)} МБ`;
    document.getElementById("perf-ram-nonpaged").textContent = `${s.kernel_perf.nonpaged_pool_mb.toFixed(0)} МБ`;

    // RAM Top-8 processes bar card
    const ramTopEl = document.getElementById("ram-top-list");
    if (ramTopEl && Array.isArray(s.processes)) {
      const top = s.processes.slice().sort((a, b) => b.mem_mb - a.mem_mb).slice(0, 8);
      const maxMb = Math.max(1, top[0]?.mem_mb || 1);
      ramTopEl.innerHTML = top
        .map(
          (p) => `<div class="ram-top-row" data-rpid="${p.pid}">
            <span class="ram-top-name" title="${esc(p.name)}">${esc(p.name)} <small style="color:var(--text-muted)">(${p.pid})</small></span>
            <div class="ram-top-bar"><div class="ram-top-fill" style="width:${((p.mem_mb / maxMb) * 100).toFixed(1)}%"></div></div>
            <span class="ram-top-mb">${fmtMb(p.mem_mb)} МБ</span>
          </div>`
        )
        .join("");
    }

    // Disks
    document.getElementById("disks-grid").innerHTML = s.disks
      .map(
        (d) => `<div class="info-card">
          <div class="info-card-head">
            <span class="info-card-title">${esc(d.letter)} ${esc(d.label || d.drive_type)}</span>
            <span class="badge">${esc(d.fs_type || d.drive_type)}</span>
          </div>
          <div class="progress-track"><div class="progress-fill ${d.percent >= 90 ? "high" : ""}" style="width:${d.percent.toFixed(1)}%"></div></div>
          <div class="kv-mini"><span>Занято: <strong>${d.used_gb.toFixed(1)} ГБ (${d.percent.toFixed(0)}%)</strong></span><span>Свободно: <strong>${d.free_gb.toFixed(1)} ГБ</strong></span></div>
          <div class="kv-mini"><span>Всего: <strong>${d.total_gb.toFixed(1)} ГБ</strong></span><button type="button" class="btn-secondary sm" data-open-disk="${esc(d.letter)}">Открыть в Проводнике</button></div>
        </div>`
      )
      .join("");

    // GPU & Power
    const gpus = s.gpus || [];
    const primaryGpu = gpus.find((g) => !g.is_software) || gpus[0];
    document.getElementById("sub-gpu-val").textContent = primaryGpu
      ? `${primaryGpu.vendor} ${primaryGpu.vram_gb.toFixed(1)} ГБ`
      : "—";
    document.getElementById("gpu-grid").innerHTML = gpus.length
      ? gpus
          .map(
            (g) => `<div class="info-card">
              <div class="info-card-head">
                <span class="info-card-title">${esc(g.name || "Видеоадаптер")}</span>
                <span class="badge ${g.is_software ? "" : "ok"}">${esc(g.vendor)}${g.is_software ? " (Прогр.)" : ""}</span>
              </div>
              <div class="kv-mini"><span>Выделенная VRAM: <strong>${g.vram_gb.toFixed(2)} ГБ</strong></span><span>Общая память: <strong>${g.shared_gb.toFixed(2)} ГБ</strong></span></div>
              <div class="kv-mini"><span>Vendor ID: <strong>0x${g.vendor_id.toString(16).toUpperCase().padStart(4, "0")}</strong></span><span>Device ID: <strong>0x${g.device_id.toString(16).toUpperCase().padStart(4, "0")}</strong></span></div>
            </div>`
          )
          .join("")
      : '<div class="empty-row">Адаптеры DXGI не обнаружены</div>';

    const pw = s.power;
    if (pw) {
      const pwBadge = document.getElementById("power-badge");
      pwBadge.textContent = pw.on_ac ? "От сети (AC)" : "От батареи";
      pwBadge.className = `badge ${pw.on_ac ? "ok" : "warn"}`;
      const lifeText = pw.life_secs
        ? `${Math.floor(pw.life_secs / 3600)} ч ${Math.floor((pw.life_secs % 3600) / 60)} мин`
        : "—";
      document.getElementById("power-stats").innerHTML = `
        <div class="stat-item"><span class="stat-label">Источник питания</span><span class="stat-value">${pw.on_ac ? "Электросеть" : "Аккумулятор"}</span></div>
        <div class="stat-item"><span class="stat-label">Батарея</span><span class="stat-value">${pw.has_battery ? `${pw.battery_percent ?? "—"}%${pw.charging ? " (зарядка)" : ""}` : "Отсутствует (ПК)"}</span></div>
        <div class="stat-item"><span class="stat-label">Экономия заряда</span><span class="stat-value">${pw.battery_saver ? "Включена" : "Выключена"}</span></div>
        <div class="stat-item"><span class="stat-label">Оценка времени</span><span class="stat-value">${lifeText}</span></div>
      `;
    }

    // Network
    document.getElementById("perf-net-rx").textContent = window.TMCharts.formatNetRate(s.net_total_rx_kbps);
    document.getElementById("perf-net-tx").textContent = window.TMCharts.formatNetRate(s.net_total_tx_kbps);
    document.getElementById("network-list").innerHTML = s.network.length
      ? s.network
          .map(
            (n) => `<div class="info-card">
              <div class="info-card-head">
                <span class="info-card-title">${esc(n.alias)}</span>
                <span class="badge ${n.is_up ? "ok" : ""}">${n.is_up ? "Подключён" : "Отключён"}</span>
              </div>
              <div style="font-size:11.5px;color:var(--text-secondary)">${esc(n.description)}</div>
              <div class="kv-mini"><span>Приём: <strong>${window.TMCharts.formatNetRate(n.rx_kbps)}</strong></span><span>Отдача: <strong>${window.TMCharts.formatNetRate(n.tx_kbps)}</strong></span></div>
              <div class="kv-mini"><span>MAC: ${esc(n.mac || "—")}</span><span>Линк: ${n.link_speed_mbps ? `${n.link_speed_mbps} Мбит/с` : "—"}</span></div>
            </div>`
          )
          .join("")
      : '<div class="empty-row">Активные сетевые адаптеры не обнаружены</div>';
  }

  function drawPerfCharts(seriesOverride = null) {
    const cpuArr = seriesOverride?.cpu || state.cpuHistory;
    const ramArr = seriesOverride?.ram || state.ramHistory;
    const netRxArr = seriesOverride?.netRx || state.netRxHistory;
    const netTxArr = seriesOverride?.netTx || state.netTxHistory;

    window.TMCharts.drawLineChart(document.getElementById("spark-cpu"), cpuArr, "#60cdff", "rgba(96,205,255,0.22)", { compact: true });
    window.TMCharts.drawLineChart(document.getElementById("spark-ram"), ramArr, "#b4a0ff", "rgba(180,160,255,0.22)", { compact: true });
    const netSum = netRxArr.map((v, i) => v + netTxArr[i]);
    const netPeak = Math.max(100, ...netSum);
    window.TMCharts.drawLineChart(document.getElementById("spark-net"), netSum, "#ff9f43", "rgba(255,159,67,0.22)", { compact: true, maxVal: netPeak });

    if (state.perfSub === "cpu") {
      if (state.cpuPerCore) {
        const grid = document.getElementById("cpu-cores-grid");
        const count = state.coreHistories.length;
        if (grid.children.length !== count) {
          grid.innerHTML = state.coreHistories
            .map(
              (_, i) =>
                `<div class="core-cell"><div class="core-cell-head"><span>ЦП ${i}</span><strong id="core-pct-${i}">0%</strong></div><canvas id="core-cv-${i}"></canvas></div>`
            )
            .join("");
        }
        state.coreHistories.forEach((arr, i) => {
          const last = arr[arr.length - 1] || 0;
          const lbl = document.getElementById(`core-pct-${i}`);
          if (lbl) lbl.textContent = `${last.toFixed(0)}%`;
          window.TMCharts.drawLineChart(document.getElementById(`core-cv-${i}`), arr, "#60cdff", "rgba(96,205,255,0.24)", { compact: true });
        });
      } else {
        window.TMCharts.drawLineChart(document.getElementById("cpu-chart"), cpuArr, "#60cdff", "rgba(96,205,255,0.26)");
      }
    } else if (state.perfSub === "ram") {
      window.TMCharts.drawLineChart(document.getElementById("ram-chart"), ramArr, "#b4a0ff", "rgba(180,160,255,0.26)");
    } else if (state.perfSub === "network") {
      window.TMCharts.drawDualNetworkChart(document.getElementById("net-chart"), netRxArr, netTxArr);
    }
  }

  async function loadPorts() {
    if (!invoke) return;
    try {
      state.netConnections = await invoke("get_network_connections");
      renderPortsTable();
    } catch (err) {
      showAlert(`Ошибка загрузки портов: ${err}`);
    }
  }

  function renderPortsTable() {
    const tbody = document.getElementById("ports-tbody");
    if (!tbody) return;
    const q = (document.getElementById("ports-filter")?.value || "").trim().toLowerCase();
    const stFilter = document.getElementById("ports-state")?.value || "all";
    const list = state.netConnections.filter((c) => {
      if (stFilter !== "all" && c.state !== stFilter) return false;
      if (q) {
        const hay = `${c.proto} ${c.local_addr}:${c.local_port} ${c.remote_addr}:${c.remote_port} ${c.pid} ${c.process_name}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });
    if (!list.length) {
      tbody.innerHTML = '<tr><td colspan="6" class="empty-row">Соединения не найдены</td></tr>';
      return;
    }
    tbody.innerHTML = list
      .slice(0, 400)
      .map((c) => {
        const stCls = c.state === "LISTENING" ? "ports-state-listen" : c.state === "ESTABLISHED" ? "ports-state-est" : "";
        const rem = c.remote_addr === "*" ? "*" : `${c.remote_addr}:${c.remote_port}`;
        return `<tr data-ppid="${c.pid}">
          <td><span class="badge">${esc(c.proto)}</span></td>
          <td style="font-family:Consolas,monospace;font-size:11.5px">${esc(c.local_addr)}:${c.local_port}</td>
          <td style="font-family:Consolas,monospace;font-size:11.5px">${esc(rem)}</td>
          <td class="${stCls}">${esc(c.state)}</td>
          <td class="num pid-cell">${c.pid}</td>
          <td class="name-cell" title="${esc(c.process_name)}">${esc(c.process_name)}</td>
        </tr>`;
      })
      .join("");
  }

  function exportPortsCsv() {
    if (!state.netConnections.length) {
      showAlert("Сначала обновите список портов.");
      return;
    }
    const header = "Protocol,LocalAddr,LocalPort,RemoteAddr,RemotePort,State,PID,Process\n";
    const rows = state.netConnections.map(
      (c) => `${c.proto},${c.local_addr},${c.local_port},${c.remote_addr},${c.remote_port},${c.state},${c.pid},"${String(c.process_name).replace(/"/g, '""')}"`
    );
    const blob = new Blob([header + rows.join("\n")], { type: "text/csv;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `ports-${new Date().toISOString().replace(/[:.]/g, "-")}.csv`;
    a.click();
    URL.revokeObjectURL(url);
    showAlert(`Экспортировано ${state.netConnections.length} соединений в CSV.`, "success", 3500);
  }

  async function loadServices() {
    if (!invoke) return;
    try {
      state.services = await invoke("get_services");
      renderServicesTable();
    } catch (err) {
      showAlert(`Ошибка загрузки служб: ${err}`);
    }
  }

  function renderServicesTable() {
    const filter = document.getElementById("svc-filter").value;
    const q = state.searchQuery.trim().toLowerCase();
    const list = state.services.filter((s) => {
      if (filter === "running" && s.state_key !== "running") return false;
      if (filter === "stopped" && s.state_key !== "stopped") return false;
      if (q && !s.name.toLowerCase().includes(q) && !s.display_name.toLowerCase().includes(q)) return false;
      return true;
    });

    document.getElementById("svc-count").textContent = String(list.length);
    const selObj = state.services.find((s) => s.name === state.selectedService);
    document.getElementById("svc-start-btn").disabled = !selObj || selObj.state_key === "running";
    document.getElementById("svc-stop-btn").disabled = !selObj || selObj.state_key === "stopped";
    document.getElementById("svc-restart-btn").disabled = !selObj;
    document.getElementById("svc-goto-pid-btn").disabled = !selObj || !selObj.pid;

    const tbody = document.getElementById("svc-tbody");
    if (!list.length) {
      tbody.innerHTML = '<tr><td colspan="4" class="empty-row">Службы не найдены</td></tr>';
      return;
    }
    tbody.innerHTML = list
      .map((s) => {
        const sel = s.name === state.selectedService ? "selected" : "";
        const badge = s.state_key === "running" ? "ok" : s.state_key === "stopped" ? "" : "warn";
        return (
          `<tr data-svc="${esc(s.name)}" class="${sel}">` +
          `<td class="name-cell" title="${esc(s.name)}">${esc(s.name)}</td>` +
          `<td title="${esc(s.display_name)}">${esc(s.display_name)}</td>` +
          `<td class="num pid-cell">${s.pid || "—"}</td>` +
          `<td><span class="badge ${badge}">${esc(s.state_label)}</span></td>` +
          `</tr>`
        );
      })
      .join("");
  }

  async function loadStartupItems() {
    if (!invoke) return;
    try {
      state.startupItems = await invoke("get_startup_items");
      renderStartupTable();
    } catch (err) {
      showAlert(`Ошибка загрузки автозагрузки: ${err}`);
    }
  }

  function renderStartupTable() {
    const q = state.searchQuery.trim().toLowerCase();
    const list = q
      ? state.startupItems.filter(
          (i) => i.name.toLowerCase().includes(q) || i.command.toLowerCase().includes(q)
        )
      : state.startupItems;
    document.getElementById("startup-count").textContent = String(list.length);
    const selObj = state.startupItems.find(
      (i) => state.selectedStartup && i.name === state.selectedStartup.name && i.scope === state.selectedStartup.scope
    );
    document.getElementById("startup-toggle-btn").disabled = !selObj;
    document.getElementById("startup-open-btn").disabled = !selObj;
    if (selObj) {
      document.getElementById("startup-toggle-btn").textContent = selObj.enabled ? "Отключить" : "Включить";
    }

    const tbody = document.getElementById("startup-tbody");
    if (!list.length) {
      tbody.innerHTML = '<tr><td colspan="4" class="empty-row">Элементы автозагрузки не найдены</td></tr>';
      return;
    }
    tbody.innerHTML = list
      .map((i) => {
        const isSel = selObj && selObj.name === i.name && selObj.scope === i.scope;
        return (
          `<tr data-sname="${esc(i.name)}" data-scope="${esc(i.scope)}" class="${isSel ? "selected" : ""}">` +
          `<td class="name-cell">${esc(i.name)}</td>` +
          `<td><span class="badge">${esc(i.scope)}</span></td>` +
          `<td><span class="badge ${i.enabled ? "ok" : "err"}">${i.enabled ? "Включено" : "Отключено"}</span></td>` +
          `<td class="path-cell" title="${esc(i.command)}">${esc(i.command)}</td>` +
          `</tr>`
        );
      })
      .join("");
  }

  function renderUsers() {
    const s = state.snapshot;
    if (!s) return;
    const map = new Map();
    for (const p of s.processes) {
      const key = p.user || "Неизвестно / Система";
      if (!map.has(key)) map.set(key, { user: key, cpu: 0, mem: 0, procs: [] });
      const g = map.get(key);
      g.cpu += p.cpu_percent;
      g.mem += p.mem_mb;
      g.procs.push(p);
    }
    const groups = Array.from(map.values()).sort((a, b) => b.mem - a.mem);
    document.getElementById("users-count").textContent = String(groups.length);
    document.getElementById("users-grid").innerHTML = groups
      .map((g) => {
        const topProcs = g.procs.slice().sort((a, b) => b.mem_mb - a.mem_mb).slice(0, 12);
        return `<div class="user-card">
          <div class="user-card-head">
            <strong>${esc(g.user)}</strong>
            <span class="badge ok">${g.procs.length} проц.</span>
          </div>
          <div class="kv-mini">
            <span>Суммарно CPU: <strong>${g.cpu.toFixed(1)}%</strong></span>
            <span>Память: <strong>${(g.mem / 1024).toFixed(2)} ГБ</strong></span>
          </div>
          <div class="user-procs">
            ${topProcs
              .map(
                (p) =>
                  `<div class="user-proc-row" data-upid="${p.pid}"><span>${esc(p.name)} (${p.pid})</span><span>${fmtMb(p.mem_mb)} МБ · ${p.cpu_percent.toFixed(1)}%</span></div>`
              )
              .join("")}
          </div>
        </div>`;
      })
      .join("");
  }

  // Actions
  const actions = {
    invoke,
    copyText,
    getIcon: getCachedIcon,
    async requestKill(pid, name) {
      const isCrit = CRITICAL_PROCS.has(String(name || "").toLowerCase());
      if (!settings.confirmKill && !isCrit) {
        await actions.killNow(pid, name);
        return;
      }
      state.pendingKill = { pid, name, tree: false };
      document.getElementById("modal-title").textContent = isCrit
        ? "КРИТИЧЕСКИЙ ПРОЦЕСС WINDOWS!"
        : "Завершить задачу?";
      document.getElementById("critical-warn-box").classList.toggle("hidden", !isCrit);
      document.getElementById("modal-message").textContent =
        `Завершить процесс «${name}» (PID: ${pid})? Несохранённые данные могут быть потеряны.`;
      document.getElementById("confirm-modal").classList.remove("hidden");
    },
    async killNow(pid, name) {
      try {
        const ok = await invoke("kill_process", { pid });
        if (ok) {
          showAlert(`Процесс «${name}» (PID: ${pid}) завершён.`, "success", 3500);
          if (state.selectedPid === pid) state.selectedPid = null;
          await fetchSnapshot();
        } else {
          showAlert(`Не удалось завершить «${name}» (PID: ${pid}). Недостаточно прав или системная защита.`);
        }
      } catch (err) {
        showAlert(`Ошибка завершения: ${err}`);
      }
    },
    async killTree(pid, name) {
      try {
        const cnt = await invoke("kill_process_tree", { pid });
        showAlert(`Завершено дерево процессов «${name}» (${cnt} шт.).`, "success", 4000);
        await fetchSnapshot();
      } catch (err) {
        showAlert(`${err}`);
      }
    },
    async restartProc(pid, name) {
      try {
        await invoke("restart_process", { pid });
        showAlert(`Процесс «${name}» перезапущен.`, "success", 4000);
        setTimeout(fetchSnapshot, 500);
      } catch (err) {
        showAlert(`${err}`);
      }
    },
    async suspend(pid, name, doSuspend) {
      try {
        const cnt = await invoke("suspend_process", { pid, suspend: doSuspend });
        showAlert(
          doSuspend
            ? `Приостановлен процесс «${name}» (${cnt} потоков).`
            : `Возобновлён процесс «${name}» (${cnt} потоков).`,
          "success",
          3500
        );
        await fetchSnapshot();
      } catch (err) {
        showAlert(`${err}`);
      }
    },
    async setPriority(pid, name, priority) {
      try {
        await invoke("set_process_priority", { pid, priority });
        showAlert(`Приоритет процесса «${name}» изменён.`, "success", 3500);
        await fetchSnapshot();
      } catch (err) {
        showAlert(`${err}`);
      }
    },
    async toggleEco(pid, name, enabled) {
      try {
        await invoke("set_efficiency_mode", { pid, enabled });
        showAlert(
          enabled
            ? `Режим эффективности (EcoQoS) включён для «${name}».`
            : `Обычный режим возвращён для «${name}».`,
          "success",
          3500
        );
        await fetchSnapshot();
      } catch (err) {
        showAlert(`${err}`);
      }
    },
    async openAffinity(pid, name) {
      try {
        const res = await invoke("get_process_affinity", { pid });
        state.affinityTarget = { pid, name };
        document.getElementById("affinity-subtitle").textContent =
          `Логические ядра ЦП для процесса «${name}» (PID: ${pid}):`;
        const grid = document.getElementById("affinity-grid");
        const count = Math.min(32, res.logical_cores || 1);
        const pMask = BigInt(res.process_mask || 0);
        const sMask = BigInt(res.system_mask || 0);
        let html = "";
        for (let i = 0; i < count; i++) {
          const bit = 1n << BigInt(i);
          html += `<label class="aff-item"><input type="checkbox" data-core="${i}" ${(pMask & bit) !== 0n ? "checked" : ""} ${(sMask & bit) !== 0n ? "" : "disabled"} /> ЦП ${i}</label>`;
        }
        grid.innerHTML = html;
        document.getElementById("affinity-modal").classList.remove("hidden");
      } catch (err) {
        showAlert(`${err}`);
      }
    },
    async setAffinity(pid, name, mask) {
      try {
        await invoke("set_process_affinity", { pid, mask });
        showAlert(`Сходство ядер обновлено для «${name}».`, "success", 3500);
      } catch (err) {
        showAlert(`${err}`);
      }
    },
    async createDump(pid, name) {
      try {
        const path = await invoke("create_dump_file", { pid, name });
        showAlert(`Дамп сохранён: ${path}`, "success", 7000);
      } catch (err) {
        showAlert(`${err}`);
      }
    },
    async openFileLocation(path) {
      try {
        await invoke("open_file_location", { path });
      } catch (err) {
        showAlert(`${err}`);
      }
    },
    async openWindowsProperties(path) {
      try {
        await invoke("open_windows_properties", { path });
      } catch (err) {
        showAlert(`${err}`);
      }
    },
  };

  async function fetchSnapshot() {
    if (!invoke || state.inFlight) return;
    state.inFlight = true;
    try {
      const snap = await invoke("get_snapshot");
      state.snapshot = snap;

      state.cpuHistory.push(snap.cpu_percent);
      if (state.cpuHistory.length > HISTORY_LEN) state.cpuHistory.shift();
      state.ramHistory.push(snap.ram.percent);
      if (state.ramHistory.length > HISTORY_LEN) state.ramHistory.shift();
      state.netRxHistory.push(snap.net_total_rx_kbps);
      if (state.netRxHistory.length > HISTORY_LEN) state.netRxHistory.shift();
      state.netTxHistory.push(snap.net_total_tx_kbps);
      if (state.netTxHistory.length > HISTORY_LEN) state.netTxHistory.shift();

      if (snap.per_core_cpu?.length) {
        if (state.coreHistories.length !== snap.per_core_cpu.length) {
          state.coreHistories = snap.per_core_cpu.map(() => new Array(HISTORY_LEN).fill(0));
        }
        snap.per_core_cpu.forEach((v, i) => {
          state.coreHistories[i].push(v);
          if (state.coreHistories[i].length > HISTORY_LEN) state.coreHistories[i].shift();
        });
      }

      renderMetrics();
      renderCurrentTable();
      requestMissingIcons(snap.processes);
      const nextSeries = {
        cpu: state.cpuHistory.slice(),
        ram: state.ramHistory.slice(),
        netRx: state.netRxHistory.slice(),
        netTx: state.netTxHistory.slice(),
      };
      if (state.activeTab === "performance") {
        window.TMCharts.animateCharts(state.prevChartSnap, nextSeries, drawPerfCharts);
      }
      state.prevChartSnap = nextSeries;
    } catch (err) {
      showAlert(`Ошибка получения данных: ${err}`);
    } finally {
      state.inFlight = false;
    }
  }

  function showContextMenu(x, y, pid) {
    const proc = findProc(pid);
    if (!proc) return;
    state.contextPid = pid;
    state.selectedPid = pid;
    updateActionButtons();
    renderCurrentTable();

    document.getElementById("ctx-suspend").textContent = proc.suspended
      ? "Возобновить процесс"
      : "Приостановить процесс";
    document.getElementById("ctx-eco").textContent = proc.efficiency
      ? "Отключить режим эффективности"
      : "Режим эффективности";
    document.getElementById("ctx-goto-details").classList.toggle(
      "hidden",
      state.activeTab === "details"
    );

    const menu = document.getElementById("context-menu");
    menu.classList.remove("hidden");
    const rect = menu.getBoundingClientRect();
    menu.style.left = `${Math.min(x, window.innerWidth - rect.width - 8)}px`;
    menu.style.top = `${Math.min(y, window.innerHeight - rect.height - 8)}px`;
  }

  function hideContextMenu() {
    document.getElementById("context-menu").classList.add("hidden");
  }

  function bindEvents() {
    document.querySelectorAll(".nav-btn").forEach((b) =>
      b.addEventListener("click", () => switchTab(b.dataset.tab))
    );
    document.querySelectorAll(".perf-sub-btn").forEach((b) =>
      b.addEventListener("click", () => switchPerfSub(b.dataset.perf))
    );

    document.getElementById("alert-close").addEventListener("click", () =>
      document.getElementById("alert-banner").classList.add("hidden")
    );

    const searchInput = document.getElementById("search-input");
    const searchClear = document.getElementById("search-clear");
    searchInput.addEventListener("input", () => {
      state.searchQuery = searchInput.value;
      searchClear.classList.toggle("hidden", !state.searchQuery.length);
      renderCurrentTable();
    });
    searchClear.addEventListener("click", () => {
      state.searchQuery = "";
      searchInput.value = "";
      searchClear.classList.add("hidden");
      renderCurrentTable();
    });

    // Global toolbar actions
    document.getElementById("open-explorer-btn").addEventListener("click", async () => {
      try {
        await invoke("open_in_rust_explorer", { path: null });
      } catch (err) {
        showAlert(`${err}`);
      }
    });
    document.addEventListener("pointermove", (ev) => {
      const card = ev.target.closest?.(".info-card, .user-card, .setting-row, .setting-featured, .perf-sub-btn");
      if (!card) return;
      card.classList.add("reveal-card");
      const r = card.getBoundingClientRect();
      card.style.setProperty("--mx", `${ev.clientX - r.left}px`);
      card.style.setProperty("--my", `${ev.clientY - r.top}px`);
    });
    document.getElementById("admin-restart-btn").addEventListener("click", async () => {
      try {
        await invoke("restart_as_admin");
      } catch (err) {
        showAlert(`${err}`);
      }
    });

    document.getElementById("new-task-btn").addEventListener("click", () => {
      document.getElementById("newtask-input").value = "";
      document.getElementById("newtask-admin").checked = false;
      document.getElementById("newtask-modal").classList.remove("hidden");
      setTimeout(() => document.getElementById("newtask-input").focus(), 40);
    });
    document.getElementById("newtask-cancel").addEventListener("click", () =>
      document.getElementById("newtask-modal").classList.add("hidden")
    );
    document.getElementById("newtask-ok").addEventListener("click", async () => {
      const cmd = document.getElementById("newtask-input").value.trim();
      const asAdmin = document.getElementById("newtask-admin").checked;
      document.getElementById("newtask-modal").classList.add("hidden");
      if (!cmd) return;
      try {
        await invoke("run_new_task", { command: cmd, asAdmin });
        showAlert(`Запущена задача: ${cmd}`, "success", 3500);
      } catch (err) {
        showAlert(`${err}`);
      }
    });

    const topmostBtn = document.getElementById("topmost-btn");
    const applyTopmost = async (on) => {
      settings.alwaysOnTop = on;
      saveSettings();
      topmostBtn.classList.toggle("active", on);
      document.getElementById("set-always-top").checked = on;
      try {
        await invoke("set_always_on_top", { enabled: on });
      } catch (err) {
        showAlert(`${err}`);
      }
    };
    topmostBtn.addEventListener("click", () => applyTopmost(!settings.alwaysOnTop));

    const speedBtn = document.getElementById("speed-btn");
    const speedMenu = document.getElementById("speed-menu");
    const toolsBtn = document.getElementById("tools-btn");
    const toolsMenu = document.getElementById("tools-menu");

    speedBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      toolsMenu.classList.add("hidden");
      speedMenu.classList.toggle("hidden");
    });
    speedMenu.querySelectorAll("button").forEach((b) =>
      b.addEventListener("click", () => {
        state.pollMs = Number(b.dataset.speed);
        speedMenu.querySelectorAll("button").forEach((x) => x.classList.remove("active"));
        b.classList.add("active");
        speedMenu.classList.add("hidden");
        restartPollingTimer();
      })
    );

    toolsBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      speedMenu.classList.add("hidden");
      toolsMenu.classList.toggle("hidden");
    });
    toolsMenu.querySelectorAll("button").forEach((b) =>
      b.addEventListener("click", async () => {
        toolsMenu.classList.add("hidden");
        try {
          await invoke("launch_system_tool", { tool: b.dataset.tool });
        } catch (err) {
          showAlert(`${err}`);
        }
      })
    );

    document.getElementById("refresh-btn").addEventListener("click", () => {
      fetchSnapshot();
      if (state.activeTab === "services") loadServices();
      if (state.activeTab === "startup") loadStartupItems();
    });

    // Processes / Details toolbar
    document.getElementById("group-toggle-btn").addEventListener("click", (e) => {
      state.groupProcesses = !state.groupProcesses;
      e.currentTarget.classList.toggle("active", state.groupProcesses);
      renderProcessesTable(true);
    });
    document.getElementById("lock-order-btn").addEventListener("click", (e) => {
      state.orderLocked = !state.orderLocked;
      e.currentTarget.classList.toggle("active", state.orderLocked);
      showAlert(
        state.orderLocked
          ? "Порядок строк зафиксирован (значения обновляются на месте)."
          : "Автоматическая сортировка снова активна.",
        "success",
        2500
      );
    });
    ["proc-scroll", "det-scroll"].forEach((id) => {
      const sc = document.getElementById(id);
      if (!sc) return;
      sc.addEventListener("mouseenter", () => { state.hoveringTable = true; });
      sc.addEventListener("mouseleave", () => { state.hoveringTable = false; });
    });
    window.addEventListener("keydown", (ev) => {
      if (ev.key === "Control") state.ctrlHeld = true;
    });
    window.addEventListener("keyup", (ev) => {
      if (ev.key === "Control") state.ctrlHeld = false;
    });
    document.getElementById("tree-toggle-btn").addEventListener("click", (e) => {
      state.treeView = !state.treeView;
      e.currentTarget.classList.toggle("active", state.treeView);
      renderDetailsTable(true);
    });
    document.getElementById("cpu-mode-btn").addEventListener("click", (e) => {
      state.cpuPerCore = !state.cpuPerCore;
      e.currentTarget.classList.toggle("active", state.cpuPerCore);
      document.getElementById("cpu-overall-wrap").classList.toggle("hidden", state.cpuPerCore);
      document.getElementById("cpu-cores-grid").classList.toggle("hidden", !state.cpuPerCore);
      requestAnimationFrame(drawPerfCharts);
    });

    document.getElementById("proc-props-btn").addEventListener("click", () => {
      if (state.selectedPid !== null) window.TMProperties.open(state.selectedPid);
    });
    document.getElementById("det-props-btn").addEventListener("click", () => {
      if (state.selectedPid !== null) window.TMProperties.open(state.selectedPid);
    });
    document.getElementById("proc-eco-btn").addEventListener("click", () => {
      const p = findProc(state.selectedPid);
      if (p) actions.toggleEco(p.pid, p.name, !p.efficiency);
    });
    document.getElementById("proc-suspend-btn").addEventListener("click", () => {
      const p = findProc(state.selectedPid);
      if (p) actions.suspend(p.pid, p.name, !p.suspended);
    });
    document.getElementById("kill-btn").addEventListener("click", () => {
      const p = findProc(state.selectedPid);
      if (p) actions.requestKill(p.pid, p.name);
    });
    document.getElementById("det-kill-btn").addEventListener("click", () => {
      const p = findProc(state.selectedPid);
      if (p) actions.requestKill(p.pid, p.name);
    });
    document.getElementById("det-affinity-btn").addEventListener("click", () => {
      const p = findProc(state.selectedPid);
      if (p) actions.openAffinity(p.pid, p.name);
    });
    document.getElementById("det-dump-btn").addEventListener("click", () => {
      const p = findProc(state.selectedPid);
      if (p) actions.createDump(p.pid, p.name);
    });

    // Sortable headers
    document.querySelectorAll(".data-table thead th.sortable").forEach((th) => {
      th.addEventListener("click", () => {
        const tableKey = th.dataset.table;
        const key = th.dataset.sort;
        const s = state.sort[tableKey];
        if (s.key === key) {
          s.dir = s.dir === "asc" ? "desc" : "asc";
        } else {
          s.key = key;
          s.dir = ["name", "user", "arch", "status", "priority_label", "pid", "ppid"].includes(key)
            ? "asc"
            : "desc";
        }
        th.closest("thead").querySelectorAll("th.sortable").forEach((h) => {
          h.classList.remove("sorted-asc", "sorted-desc");
          const ind = h.querySelector(".sort-indicator");
          if (ind) ind.textContent = "";
          if (h.dataset.sort === s.key) {
            h.classList.add(s.dir === "asc" ? "sorted-asc" : "sorted-desc");
            if (ind) ind.textContent = s.dir === "asc" ? "▲" : "▼";
          }
        });
        renderCurrentTable(true);
      });
    });

    // Row click, dblclick & right-click for both Process tables
    ["proc-tbody", "det-tbody"].forEach((id) => {
      const tbody = document.getElementById(id);
      tbody.addEventListener("click", (ev) => {
        const propBtn = ev.target.closest("button[data-open-prop]");
        if (propBtn) {
          ev.stopPropagation();
          const pid = Number(propBtn.dataset.openProp);
          state.selectedPid = pid;
          updateActionButtons();
          window.TMProperties.open(pid);
          return;
        }
        const row = ev.target.closest("tr[data-pid]");
        if (!row) return;
        state.selectedPid = Number(row.dataset.pid);
        tbody.querySelectorAll("tr.selected").forEach((r) => r.classList.remove("selected"));
        row.classList.add("selected");
        updateActionButtons();
      });
      tbody.addEventListener("dblclick", (ev) => {
        const row = ev.target.closest("tr[data-pid]");
        if (!row) return;
        window.TMProperties.open(Number(row.dataset.pid));
      });
      tbody.addEventListener("contextmenu", (ev) => {
        const row = ev.target.closest("tr[data-pid]");
        if (!row) return;
        ev.preventDefault();
        showContextMenu(ev.clientX, ev.clientY, Number(row.dataset.pid));
      });
    });

    // Context menu actions
    document.getElementById("context-menu").addEventListener("click", (ev) => {
      const btn = ev.target.closest("button");
      if (!btn) return;
      const p = findProc(state.contextPid);
      hideContextMenu();
      if (!p) return;

      if (btn.dataset.priority) {
        actions.setPriority(p.pid, p.name, btn.dataset.priority);
        return;
      }
      switch (btn.dataset.action) {
        case "props": window.TMProperties.open(p.pid); break;
        case "win-props": actions.openWindowsProperties(p.exe_path); break;
        case "kill": actions.requestKill(p.pid, p.name); break;
        case "kill-tree": actions.killTree(p.pid, p.name); break;
        case "restart": actions.restartProc(p.pid, p.name); break;
        case "suspend": actions.suspend(p.pid, p.name, !p.suspended); break;
        case "affinity": actions.openAffinity(p.pid, p.name); break;
        case "eco": actions.toggleEco(p.pid, p.name, !p.efficiency); break;
        case "open-rust-explorer": invoke("open_in_rust_explorer", { path: p.exe_path || null }); break;
        case "open-folder": actions.openFileLocation(p.exe_path); break;
        case "dump": actions.createDump(p.pid, p.name); break;
        case "goto-details":
          state.selectedPid = p.pid;
          switchTab("details");
          break;
        case "copy-pid": copyText(p.pid, `PID ${p.pid} скопирован`); break;
        case "copy-name": copyText(p.name, `Имя ${p.name} скопировано`); break;
        case "copy-path": copyText(p.exe_path || p.name, "Путь скопирован"); break;
        case "search": invoke("search_online", { query: p.name }); break;
      }
    });

    // Users click -> open Properties
    document.getElementById("users-grid").addEventListener("click", (ev) => {
      const row = ev.target.closest(".user-proc-row[data-upid]");
      if (row) window.TMProperties.open(Number(row.dataset.upid));
    });

    // RAM Top-8 click -> Properties
    document.getElementById("ram-top-list")?.addEventListener("click", (ev) => {
      const row = ev.target.closest(".ram-top-row[data-rpid]");
      if (row) window.TMProperties.open(Number(row.dataset.rpid));
    });

    // Disks "Open in Rust Explorer"
    document.getElementById("disks-grid")?.addEventListener("click", (ev) => {
      const btn = ev.target.closest("button[data-open-disk]");
      if (!btn) return;
      invoke("open_in_rust_explorer", { path: btn.dataset.openDisk }).catch((err) => showAlert(`${err}`));
    });

    // Ports toolbar & click -> Properties
    document.getElementById("ports-refresh-btn")?.addEventListener("click", loadPorts);
    document.getElementById("ports-export-btn")?.addEventListener("click", exportPortsCsv);
    document.getElementById("ports-filter")?.addEventListener("input", renderPortsTable);
    document.getElementById("ports-state")?.addEventListener("change", renderPortsTable);
    document.getElementById("ports-tbody")?.addEventListener("click", (ev) => {
      const row = ev.target.closest("tr[data-ppid]");
      if (!row) return;
      const pid = Number(row.dataset.ppid);
      if (pid > 0) window.TMProperties.open(pid);
    });

    // Services
    document.getElementById("svc-filter").addEventListener("change", renderServicesTable);
    document.getElementById("svc-tbody").addEventListener("click", (ev) => {
      const row = ev.target.closest("tr[data-svc]");
      if (!row) return;
      state.selectedService = row.dataset.svc;
      renderServicesTable();
    });
    const doSvc = async (action) => {
      if (!state.selectedService) return;
      try {
        const msg = await invoke("control_service_action", { name: state.selectedService, action });
        showAlert(msg, "success", 4000);
        setTimeout(loadServices, 500);
      } catch (err) {
        showAlert(`${err}`);
      }
    };
    document.getElementById("svc-start-btn").addEventListener("click", () => doSvc("start"));
    document.getElementById("svc-stop-btn").addEventListener("click", () => doSvc("stop"));
    document.getElementById("svc-restart-btn").addEventListener("click", () => doSvc("restart"));
    document.getElementById("svc-goto-pid-btn").addEventListener("click", () => {
      const svc = state.services.find((s) => s.name === state.selectedService);
      if (svc?.pid) {
        state.selectedPid = svc.pid;
        switchTab("details");
      }
    });
    document.getElementById("svc-msc-btn").addEventListener("click", () =>
      invoke("launch_system_tool", { tool: "services" })
    );

    // Startup
    document.getElementById("startup-tbody").addEventListener("click", (ev) => {
      const row = ev.target.closest("tr[data-sname]");
      if (!row) return;
      state.selectedStartup = { name: row.dataset.sname, scope: row.dataset.scope };
      renderStartupTable();
    });
    document.getElementById("startup-toggle-btn").addEventListener("click", async () => {
      const item = state.startupItems.find(
        (i) => state.selectedStartup && i.name === state.selectedStartup.name && i.scope === state.selectedStartup.scope
      );
      if (!item) return;
      try {
        await invoke("toggle_startup_item", {
          scope: item.scope,
          name: item.name,
          enabled: !item.enabled,
        });
        showAlert(
          `${item.name}: ${!item.enabled ? "включено" : "отключено"} в автозагрузке.`,
          "success",
          3500
        );
        loadStartupItems();
      } catch (err) {
        showAlert(`${err}`);
      }
    });
    document.getElementById("startup-open-btn").addEventListener("click", () => {
      const item = state.startupItems.find(
        (i) => state.selectedStartup && i.name === state.selectedStartup.name && i.scope === state.selectedStartup.scope
      );
      if (!item) return;
      const m = item.command.match(/^"([^"]+)"|^(\S+)/);
      const path = m ? m[1] || m[2] : item.command;
      actions.openFileLocation(path);
    });
    document.getElementById("startup-refresh-btn").addEventListener("click", loadStartupItems);

    // Affinity modal
    document.getElementById("affinity-all").addEventListener("click", () => {
      document.querySelectorAll("#affinity-grid input[type=checkbox]:not(:disabled)").forEach((cb) => {
        cb.checked = true;
      });
    });
    document.getElementById("affinity-cancel").addEventListener("click", () =>
      document.getElementById("affinity-modal").classList.add("hidden")
    );
    document.getElementById("affinity-save").addEventListener("click", async () => {
      if (!state.affinityTarget) return;
      let mask = 0n;
      document.querySelectorAll("#affinity-grid input[data-core]").forEach((cb) => {
        if (cb.checked) mask |= 1n << BigInt(cb.dataset.core);
      });
      document.getElementById("affinity-modal").classList.add("hidden");
      await actions.setAffinity(state.affinityTarget.pid, state.affinityTarget.name, Number(mask));
    });

    // Confirm modal
    document.getElementById("modal-cancel").addEventListener("click", () => {
      state.pendingKill = null;
      document.getElementById("confirm-modal").classList.add("hidden");
    });
    document.getElementById("modal-confirm").addEventListener("click", async () => {
      const t = state.pendingKill;
      state.pendingKill = null;
      document.getElementById("confirm-modal").classList.add("hidden");
      if (t) await actions.killNow(t.pid, t.name);
    });

    // Settings
    const sDefTab = document.getElementById("set-default-tab");
    const sPoll = document.getElementById("set-poll-ms");
    const sConfirm = document.getElementById("set-confirm-kill");
    const sTop = document.getElementById("set-always-top");
    const sCompact = document.getElementById("set-compact");
    const sTheme = document.getElementById("set-theme");
    const sSlim = document.getElementById("set-slim-sidebar");
    const sAnim = document.getElementById("set-anim-profile");
    const sReduced = document.getElementById("set-reduced-motion");
    const applyThemeAndAccent = (broadcast = false) => {
      document.body.classList.remove("theme-matte", "theme-oled", "theme-light");
      if (window.RustSuiteThemes) {
        const t = window.RustSuiteThemes.apply(settings.theme || "liquid-glass");
        settings.theme = t.id;
        if (broadcast && invoke) window.RustSuiteThemes.saveShared(invoke, t.id);
      } else {
        document.body.classList.add(`theme-${settings.theme || "matte"}`);
      }
      document.body.classList.remove("accent-cyan", "accent-emerald", "accent-violet", "accent-amber", "accent-mono");
      document.body.classList.add(`accent-${settings.accent || "cyan"}`);
      document.querySelectorAll("#accent-swatches .swatch").forEach((sw) => {
        sw.classList.toggle("active", sw.dataset.accent === (settings.accent || "cyan"));
      });
      const sg = document.getElementById("settings-theme-gallery");
      if (sg && window.RustSuiteThemes) {
        window.RustSuiteThemes.renderGallery(sg, settings.theme, (id) => {
          settings.theme = id;
          applyThemeAndAccent(true);
          saveSettings();
        });
      }
    };
    const applyAnimProfile = () => {
      document.body.classList.remove("anim-strict", "anim-smooth", "anim-minimal");
      document.body.classList.add(`anim-${settings.animProfile || "strict"}`);
    };
    sDefTab.value = settings.defaultTab;
    sPoll.value = String(settings.pollMs);
    sConfirm.checked = settings.confirmKill;
    sTop.checked = settings.alwaysOnTop;
    sCompact.checked = settings.compact;
    if (sTheme) sTheme.value = settings.theme || "matte";
    if (sSlim) sSlim.checked = Boolean(settings.slimSidebar);
    sAnim.value = settings.animProfile || "strict";
    sReduced.checked = settings.reducedMotion;
    document.body.classList.toggle("compact", settings.compact);
    document.body.classList.toggle("slim-sidebar", Boolean(settings.slimSidebar));
    document.body.classList.toggle("reduced-motion", settings.reducedMotion);
    applyThemeAndAccent();
    applyAnimProfile();
    topmostBtn.classList.toggle("active", settings.alwaysOnTop);

    sTheme?.addEventListener("change", () => {
      settings.theme = sTheme.value;
      applyThemeAndAccent(true);
      saveSettings();
    });
    const openTmThemes = () => {
      window.RustSuiteThemes?.renderGallery(document.getElementById("tm-theme-gallery"), settings.theme, (id) => {
        settings.theme = id;
        applyThemeAndAccent(true);
        saveSettings();
      });
      document.getElementById("tm-themes-modal")?.classList.remove("hidden");
    };
    document.getElementById("open-themes-btn")?.addEventListener("click", openTmThemes);
    document.getElementById("tm-themes-close")?.addEventListener("click", () => document.getElementById("tm-themes-modal")?.classList.add("hidden"));
    document.getElementById("tm-themes-modal")?.addEventListener("click", (ev) => {
      if (ev.target.id === "tm-themes-modal") ev.currentTarget.classList.add("hidden");
    });
    document.getElementById("open-taskbar-btn")?.addEventListener("click", () => {
      invoke("open_rust_taskbar").catch((err) => showAlert(`${err}`));
    });
    (async () => {
      const shared = await window.RustSuiteThemes?.loadShared(invoke);
      if (shared && shared !== settings.theme) {
        settings.theme = shared;
        applyThemeAndAccent(false);
        saveSettings();
      }
    })();
    setInterval(async () => {
      const shared = await window.RustSuiteThemes?.loadShared(invoke);
      if (shared && shared !== settings.theme) {
        settings.theme = shared;
        applyThemeAndAccent(false);
        saveSettings();
      }
    }, 3000);
    document.getElementById("accent-swatches")?.addEventListener("click", (ev) => {
      const sw = ev.target.closest(".swatch[data-accent]");
      if (!sw) return;
      settings.accent = sw.dataset.accent;
      applyThemeAndAccent();
      saveSettings();
    });
    sSlim?.addEventListener("change", () => {
      settings.slimSidebar = sSlim.checked;
      document.body.classList.toggle("slim-sidebar", settings.slimSidebar);
      saveSettings();
      requestAnimationFrame(updateNavPill);
    });

    sAnim.addEventListener("change", () => {
      settings.animProfile = sAnim.value;
      applyAnimProfile();
      saveSettings();
    });

    document.getElementById("export-json-btn").addEventListener("click", () => {
      if (!state.snapshot) return;
      const blob = new Blob([JSON.stringify(state.snapshot, null, 2)], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `system-snapshot-${new Date().toISOString().replace(/[:.]/g, "-")}.json`;
      a.click();
      URL.revokeObjectURL(url);
      showAlert("Снимок системы экспортирован в JSON.", "success", 3500);
    });

    document.getElementById("copy-cpu-summary-btn").addEventListener("click", () => {
      const s = state.snapshot;
      if (!s) return;
      const lines = [
        `CPU: ${s.cpu_brand} (${s.logical_cores} потоков) — ${s.cpu_percent.toFixed(1)}%`,
        `RAM: ${s.ram.used_gb.toFixed(2)} / ${s.ram.total_gb.toFixed(2)} ГБ (${s.ram.percent.toFixed(1)}%)`,
        `Процессы: ${s.total_processes} · Потоки: ${s.total_threads} · Дескрипторы: ${s.kernel_perf.handle_count}`,
        `Аптайм: ${fmtUptime(s.uptime_secs)}`,
        `Диски: ${s.disks.map((d) => `${d.letter} ${d.used_gb.toFixed(1)}/${d.total_gb.toFixed(1)} ГБ`).join(" | ")}`,
      ];
      copyText(lines.join("\n"), "Сводка системы скопирована");
    });

    // Command Palette (Ctrl+K) & Hotkeys (F1)
    let tmPalIdx = 0;
    let tmPalItems = [];
    const buildTmPalette = () => {
      const items = [
        { label: "Вкладка: Процессы", hint: "Ctrl+1", run: () => switchTab("processes") },
        { label: "Вкладка: Производительность", hint: "Ctrl+2", run: () => switchTab("performance") },
        { label: "Вкладка: Подробности", hint: "Ctrl+3", run: () => switchTab("details") },
        { label: "Вкладка: Службы", hint: "Ctrl+4", run: () => switchTab("services") },
        { label: "Вкладка: Автозагрузка", hint: "Ctrl+5", run: () => switchTab("startup") },
        { label: "Вкладка: Пользователи", hint: "Ctrl+6", run: () => switchTab("users") },
        { label: "Вкладка: Настройки", hint: "Ctrl+7", run: () => switchTab("settings") },
        { label: "Открыть Проводник на Rust", hint: "Действие", run: () => invoke("open_in_rust_explorer", { path: null }) },
        { label: "Запустить новую задачу", hint: "Действие", run: () => document.getElementById("new-task-btn").click() },
        { label: "Скопировать сводку системы", hint: "Экспорт", run: () => document.getElementById("copy-cpu-summary-btn").click() },
        { label: "Экспорт снимка в JSON", hint: "Экспорт", run: () => document.getElementById("export-json-btn").click() },
      ];
      (state.snapshot?.processes || []).slice(0, 60).forEach((p) => {
        items.push({
          label: `${p.name} (PID ${p.pid})`,
          hint: `${p.cpu_percent.toFixed(1)}% · ${fmtMb(p.mem_mb)} МБ`,
          run: () => { state.selectedPid = p.pid; window.TMProperties.open(p.pid); },
        });
      });
      return items;
    };
    const renderTmPalette = () => {
      const q = document.getElementById("tm-palette-input").value.trim().toLowerCase();
      const all = buildTmPalette();
      tmPalItems = q ? all.filter((i) => i.label.toLowerCase().includes(q) || i.hint.toLowerCase().includes(q)) : all;
      tmPalIdx = Math.min(tmPalIdx, Math.max(0, tmPalItems.length - 1));
      document.getElementById("tm-palette-list").innerHTML = tmPalItems.length
        ? tmPalItems.map((it, idx) => `<button type="button" class="palette-item ${idx === tmPalIdx ? "active" : ""}" data-tpi="${idx}"><span>${esc(it.label)}</span><small>${esc(it.hint)}</small></button>`).join("")
        : '<div class="empty-row">Ничего не найдено</div>';
    };
    const openTmPalette = () => {
      tmPalIdx = 0;
      const inp = document.getElementById("tm-palette-input");
      inp.value = "";
      renderTmPalette();
      document.getElementById("cmd-palette-modal").classList.remove("hidden");
      setTimeout(() => inp.focus(), 20);
    };
    document.getElementById("cmd-palette-btn").addEventListener("click", openTmPalette);
    document.getElementById("tm-palette-input").addEventListener("input", () => { tmPalIdx = 0; renderTmPalette(); });
    document.getElementById("tm-palette-input").addEventListener("keydown", (ev) => {
      if (ev.key === "Escape") document.getElementById("cmd-palette-modal").classList.add("hidden");
      else if (ev.key === "ArrowDown") { ev.preventDefault(); tmPalIdx = Math.min(tmPalItems.length - 1, tmPalIdx + 1); renderTmPalette(); }
      else if (ev.key === "ArrowUp") { ev.preventDefault(); tmPalIdx = Math.max(0, tmPalIdx - 1); renderTmPalette(); }
      else if (ev.key === "Enter") {
        const it = tmPalItems[tmPalIdx];
        document.getElementById("cmd-palette-modal").classList.add("hidden");
        if (it) it.run();
      }
    });
    document.getElementById("tm-palette-list").addEventListener("click", (ev) => {
      const b = ev.target.closest("[data-tpi]");
      if (!b) return;
      const it = tmPalItems[Number(b.dataset.tpi)];
      document.getElementById("cmd-palette-modal").classList.add("hidden");
      if (it) it.run();
    });
    document.getElementById("cmd-palette-modal").addEventListener("click", (ev) => {
      if (ev.target.id === "cmd-palette-modal") ev.currentTarget.classList.add("hidden");
    });
    document.getElementById("hotkeys-close").addEventListener("click", () =>
      document.getElementById("hotkeys-modal").classList.add("hidden")
    );
    document.getElementById("hotkeys-modal").addEventListener("click", (ev) => {
      if (ev.target.id === "hotkeys-modal") ev.currentTarget.classList.add("hidden");
    });
    window.addEventListener("keydown", (ev) => {
      if (ev.ctrlKey && ev.key.toLowerCase() === "k") { ev.preventDefault(); openTmPalette(); }
      else if (ev.key === "F1" || (ev.key === "?" && document.activeElement.tagName !== "INPUT")) {
        ev.preventDefault(); document.getElementById("hotkeys-modal").classList.remove("hidden");
      }
    });

    document.getElementById("def-tm-toggle-btn").addEventListener("click", async () => {
      const targetEnabled = !state.defaultTaskMgr.is_default;
      try {
        const st = await invoke("set_default_taskmgr", { enabled: targetEnabled });
        state.defaultTaskMgr = st;
        showAlert(
          st.is_default
            ? "Теперь этот Диспетчер задач открывается по Ctrl+Shift+Esc!"
            : "Стандартный Диспетчер задач Windows восстановлен.",
          "success",
          5000
        );
        loadDefaultTaskMgrStatus();
      } catch (err) {
        showAlert(`${err}`, "error", 7000);
      }
    });
    document.getElementById("def-tm-admin-btn").addEventListener("click", async () => {
      try {
        await invoke("restart_as_admin");
      } catch (err) {
        showAlert(`${err}`);
      }
    });

    sDefTab.addEventListener("change", () => { settings.defaultTab = sDefTab.value; saveSettings(); });
    sPoll.addEventListener("change", () => {
      settings.pollMs = Number(sPoll.value);
      state.pollMs = settings.pollMs;
      saveSettings();
      restartPollingTimer();
    });
    sConfirm.addEventListener("change", () => { settings.confirmKill = sConfirm.checked; saveSettings(); });
    sTop.addEventListener("change", () => applyTopmost(sTop.checked));
    sCompact.addEventListener("change", () => {
      settings.compact = sCompact.checked;
      document.body.classList.toggle("compact", settings.compact);
      saveSettings();
    });
    sReduced.addEventListener("change", () => {
      settings.reducedMotion = sReduced.checked;
      document.body.classList.toggle("reduced-motion", settings.reducedMotion);
      saveSettings();
    });

    // Global dismissal & hotkeys
    document.addEventListener("click", () => {
      hideContextMenu();
      speedMenu.classList.add("hidden");
      toolsMenu.classList.add("hidden");
    });

    window.addEventListener("keydown", (ev) => {
      if (ev.key === "Escape") {
        hideContextMenu();
        speedMenu.classList.add("hidden");
        toolsMenu.classList.add("hidden");
        if (window.TMProperties.isOpen()) window.TMProperties.close();
        document.getElementById("newtask-modal").classList.add("hidden");
        document.getElementById("affinity-modal").classList.add("hidden");
        document.getElementById("confirm-modal").classList.add("hidden");
        document.getElementById("tm-themes-modal")?.classList.add("hidden");
        return;
      }
      if (ev.key === "F5") {
        ev.preventDefault();
        fetchSnapshot();
        return;
      }
      if (
        ev.key === "Delete" &&
        state.selectedPid !== null &&
        document.activeElement.tagName !== "INPUT" &&
        !window.TMProperties.isOpen()
      ) {
        const p = findProc(state.selectedPid);
        if (p) actions.requestKill(p.pid, p.name);
        return;
      }
      if (ev.ctrlKey && !ev.altKey && !ev.shiftKey) {
        const tabMap = {
          "1": "processes",
          "2": "performance",
          "3": "details",
          "4": "services",
          "5": "startup",
          "6": "users",
          "7": "settings",
        };
        if (tabMap[ev.key]) {
          ev.preventDefault();
          switchTab(tabMap[ev.key]);
        }
      }
    });

    window.addEventListener("resize", () => {
      updateNavPill();
      if (state.activeTab === "performance") drawPerfCharts();
    });
  }

  function init() {
    if (!invoke) {
      showAlert("API Tauri недоступен. Запустите приложение через Tauri.", "error", 0);
      return;
    }
    window.TMProperties.init(actions);
    bindEvents();
    if (settings.alwaysOnTop) {
      invoke("set_always_on_top", { enabled: true }).catch(() => {});
    }
    switchTab(settings.defaultTab);
    requestAnimationFrame(updateNavPill);
    loadDefaultTaskMgrStatus();
    fetchSnapshot();
    restartPollingTimer();
  }

  document.addEventListener("DOMContentLoaded", init);
})();

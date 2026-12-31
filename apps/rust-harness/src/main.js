(() => {
  "use strict";

  const invoke = window.__TAURI__?.core?.invoke;
  const listen = window.__TAURI__?.event?.listen;

  const SVG_ERR = '<svg viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="9.5" stroke="currentColor" stroke-width="1.75"/><path d="M12 7.5v5.5M12 16.5v.3" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/></svg>';
  const SVG_X = '<svg viewBox="0 0 24 24" fill="none"><path d="M6 6l12 12M18 6L6 18" stroke="currentColor" stroke-width="1.75" stroke-linecap="round"/></svg>';
  const SVG_FOLDER = '<svg viewBox="0 0 24 24" fill="none"><path d="M3 6.5A2 2 0 0 1 5 4.5h4.2l1.8 2H19a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-11z" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round"/></svg>';
  const SVG_FILE = '<svg viewBox="0 0 24 24" fill="none"><path d="M6 3h8l4 4v14H6V3z" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round"/><path d="M14 3v4h4" stroke="currentColor" stroke-width="1.6"/></svg>';
  const SVG_CHECK = '<svg class="popover-check" viewBox="0 0 24 24" fill="none"><path d="M5 12.5l4.5 4.5L19 7.5" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"/></svg>';
  const PERM_ICONS = {
    ask: '<svg viewBox="0 0 24 24" fill="none"><path d="M12 3l7.5 3.5V12c0 4.6-3.1 7.9-7.5 9-4.4-1.1-7.5-4.4-7.5-9V6.5L12 3z" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/><path d="M12 8.5v4M12 15.5v.3" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>',
    auto: '<svg viewBox="0 0 24 24" fill="none"><path d="M13 2L4.5 13H11l-1 9 8.5-11H12l1-9z" fill="currentColor" fill-opacity="0.25" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/></svg>',
    readonly: '<svg viewBox="0 0 24 24" fill="none"><rect x="5" y="10.5" width="14" height="10" rx="2" stroke="currentColor" stroke-width="1.8"/><path d="M8.5 10.5V7.5a3.5 3.5 0 1 1 7 0v3" stroke="currentColor" stroke-width="1.8"/></svg>',
  };
  const PERM_LABELS = { ask: "Спрашивать", auto: "Авто", readonly: "Только чтение" };
  const KIND_LABELS = { openai: "OpenAI API", ollama: "Ollama", anthropic: "Anthropic" };

  let modelCache = {};
  try { modelCache = JSON.parse(localStorage.getItem("hr_model_cache_v1") || "{}"); } catch {}

  const state = {
    cfg: null,
    mode: "agent",
    sessions: [],
    activeId: null,
    theme: "liquid-glass",
    busy: false,
    pendingDelta: "",
    rafScheduled: false,
    activeBubbleEl: null,
    activeRawText: "",
    lastUserPrompt: "",
    termHist: [],
    termIdx: -1,
    termFilter: "all",
    termLogs: [],
    toolCards: new Map(),
    approvalCards: new Map(),
    sideW: Number(localStorage.getItem("hr_side_w")) || 240,
    termW: Number(localStorage.getItem("hr_term_w")) || 390,
    // Settings editor draft state
    draftProviders: [],
    selectedNav: "ollama",
    formBound: false,
    detectedList: [],
    toastTimer: null,
    // Browser pane state
    browserTab: "term", // "term" | "browser"
    browserMode: "reader", // "reader" | "frame"
    browserHistory: [],
    browserLastSnap: null,
    browserLastQuery: "",
  };

  function esc(v) {
    return String(v ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }

  function nowTime() {
    const d = new Date();
    return d.toTimeString().slice(0, 8);
  }

  function saveModelCache() {
    try { localStorage.setItem("hr_model_cache_v1", JSON.stringify(modelCache)); } catch {}
  }

  function cleanApiKeyClient(raw) {
    const orig = String(raw ?? "");
    let s = orig.replace(/[\uFEFF\u200B-\u200D]/g, "").replace(/\u00A0/g, " ").trim();
    if (/^bearer\s+/i.test(s)) s = s.replace(/^bearer\s+/i, "").trim();
    let cleaned = "";
    if (s) {
      const tokens = s.split(/\s+/);
      const pure = tokens.find((t) => /^[\x21-\x7E]+$/.test(t));
      cleaned = pure !== undefined ? pure : tokens[0].replace(/[^\x21-\x7E]/g, "");
    }
    return { cleaned, changed: cleaned !== orig.trim() };
  }

  function cleanBaseUrlClient(raw) {
    return String(raw ?? "").replace(/[\uFEFF\u200B-\u200D]/g, "").replace(/\s+/g, "").replace(/\/+$/, "");
  }

  function showKeyWarn(msg) {
    const el = document.getElementById("key-warn-hint");
    if (!el) return;
    if (!msg) { el.textContent = ""; el.classList.add("hidden"); }
    else { el.textContent = msg; el.classList.remove("hidden"); }
  }

  function cloneProviders(list) {
    return (Array.isArray(list) ? list : []).map((p) => ({
      id: String(p.id || ""),
      name: String(p.name || p.id || "Custom"),
      kind: String(p.kind || "openai"),
      base_url: String(p.base_url || ""),
      api_key: String(p.api_key || ""),
      model: String(p.model || ""),
      custom_headers: String(p.custom_headers || ""),
      is_builtin: Boolean(p.is_builtin),
    }));
  }

  function getActiveProvider() {
    if (!state.cfg || !Array.isArray(state.cfg.providers)) return null;
    return state.cfg.providers.find((p) => p.id === state.cfg.active_provider_id) || state.cfg.providers[0] || null;
  }

  function syncNativeWindowTheme() {
    if (!invoke) return;
    invoke("set_window_theme", { isLight: document.body.classList.contains("is-light") }).catch(() => {});
  }

  function applyTheme(id) {
    state.theme = id;
    window.RustSuiteThemes.apply(id);
    syncNativeWindowTheme();
  }

  function renderMd(src) {
    const blocks = [];
    let text = String(src || "").replace(/```([\w+-]*)\n([\s\S]*?)```/g, (_, lang, code) => {
      const idx = blocks.length;
      blocks.push(`<div class="code-head"><span>${esc(lang || "code")}</span><button type="button" class="copy-code-btn" data-copy-idx="${idx}">Копировать</button></div><pre><code>${esc(code.replace(/\n$/, ""))}</code></pre>`);
      return `@@CODE_${idx}@@`;
    });
    text = esc(text)
      .replace(/`([^`\n]+)`/g, "<code>$1</code>")
      .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
      .replace(/^### (.*)$/gm, "<strong>$1</strong>")
      .replace(/^## (.*)$/gm, "<strong style='font-size:14px'>$1</strong>")
      .replace(/\n/g, "<br/>");
    text = text.replace(/@@CODE_(\d+)@@/g, (_, i) => blocks[Number(i)] || "");
    return text;
  }

  function setProviderDot(status, title) {
    const dot = document.getElementById("provider-status-dot");
    if (!dot) return;
    dot.classList.remove("online", "offline", "checking");
    dot.classList.add(status);
    dot.title = title;
  }

  async function checkProviderStatus() {
    const p = getActiveProvider();
    if (!invoke || !p) return;
    setProviderDot("checking", `Проверка подключения к ${p.name}...`);
    try {
      const res = await invoke("check_provider_health", {
        kind: p.kind, baseUrl: p.base_url, apiKey: p.api_key || null, customHeaders: p.custom_headers || null,
      });
      if (res?.ok) setProviderDot("online", `Подключено: ${p.name} · ${res.latency_ms} мс`);
      else setProviderDot("offline", `${p.name}: ${res?.message || "офлайн"}`);
    } catch {
      setProviderDot("offline", "Ошибка проверки подключения");
    }
  }

  function updatePermissionUI() {
    const mode = state.cfg?.permission_mode || "ask";
    const lbl = PERM_LABELS[mode] || "Спрашивать";
    const pill = document.getElementById("perm-pill");
    if (pill) pill.className = `perm-pill mode-${mode}`;
    const icon = document.getElementById("perm-icon");
    if (icon) icon.innerHTML = PERM_ICONS[mode] || PERM_ICONS.ask;
    const pl = document.getElementById("perm-label");
    if (pl) pl.textContent = lbl;
    document.querySelectorAll(".perm-opt").forEach((b) => b.classList.toggle("active", b.dataset.perm === mode));

    const sbDot = document.getElementById("sb-perm-dot");
    if (sbDot) sbDot.className = `perm-dot ${mode}`;
    const sbLbl = document.getElementById("sb-perm-label");
    if (sbLbl) sbLbl.textContent = lbl;
  }

  function updateHeaderLabels() {
    if (!state.cfg) return;
    const p = getActiveProvider();
    const ws = state.cfg.workspace || "C:\\";
    document.getElementById("ws-label").textContent = ws;
    document.getElementById("sb-ws-label").textContent = ws;
    document.getElementById("provider-label").textContent = p ? p.name : state.cfg.provider;
    document.getElementById("model-label").textContent = p ? (p.model || "выбрать модель") : state.cfg.model;
    document.getElementById("sb-model-label").textContent = p ? `${p.name} · ${p.model || "—"}` : `${state.cfg.provider} · ${state.cfg.model}`;
    renderProviderPopover();
    updatePermissionUI();
  }

  /* ================= TERMINAL LIVE JOURNAL ================= */
  function appendTermLog(kind, status, tag, body) {
    state.termLogs.push({ kind, status, tag, body: String(body || ""), time: nowTime() });
    if (state.termLogs.length > 180) state.termLogs.shift();
    renderTermLogs();
  }

  function renderTermLogs() {
    const out = document.getElementById("term-output");
    const countLbl = document.getElementById("term-count-lbl");
    if (!out) return;
    const filtered = state.termLogs.filter((l) => state.termFilter === "all" || l.kind === state.termFilter);
    if (countLbl) countLbl.textContent = `${filtered.length} событий`;
    if (!filtered.length) {
      out.innerHTML = '<div class="term-welcome">Здесь в реальном времени отображаются все действия агента (файлы, команды, браузер) и вывод PowerShell.</div>';
      return;
    }
    out.innerHTML = filtered.map((l) => {
      const shortBody = l.body.length > 2200 ? l.body.slice(0, 2200) + "\n… (сокращено)" : l.body;
      return `<div class="term-entry ${l.kind} ${l.status}">
        <div class="term-entry-head">
          <span class="term-tag">${esc(l.tag)}</span>
          <span class="term-time">${esc(l.time)}</span>
        </div>
        ${shortBody ? `<div class="term-entry-body">${esc(shortBody)}</div>` : ""}
      </div>`;
    }).join("");
    out.scrollTop = out.scrollHeight;
  }

  /* ================= RIGHT DRAWER TABS (TERMINAL | BROWSER) ================= */
  function setRightTab(tab, ensureOpen = false) {
    state.browserTab = tab;
    const dr = document.getElementById("term-drawer");
    const sp = document.getElementById("split-right");
    if (ensureOpen && dr?.classList.contains("collapsed")) {
      dr.classList.remove("collapsed");
      sp?.classList.remove("hidden");
      document.getElementById("toggle-term-btn")?.classList.add("active");
    }
    document.getElementById("rtab-term")?.classList.toggle("active", tab === "term");
    document.getElementById("rtab-browser")?.classList.toggle("active", tab === "browser");
    document.getElementById("drawer-term")?.classList.toggle("active", tab === "term");
    document.getElementById("drawer-browser")?.classList.toggle("active", tab === "browser");
    document.getElementById("term-clear-btn")?.classList.toggle("hidden", tab !== "term");
  }

  /* ================= BUILT-IN BROWSER ================= */
  function setBrowserMode(mode) {
    state.browserMode = mode;
    document.getElementById("bmode-reader")?.classList.toggle("active", mode === "reader");
    document.getElementById("bmode-frame")?.classList.toggle("active", mode === "frame");
    document.getElementById("browser-reader")?.classList.toggle("hidden", mode !== "reader");
    document.getElementById("browser-frame-wrap")?.classList.toggle("hidden", mode !== "frame");
    if (mode === "frame") {
      const url = document.getElementById("browser-url-input").value.trim();
      const frame = document.getElementById("browser-frame");
      if (url && /^https?:\/\//i.test(url) && frame.src !== url) frame.src = url;
    }
  }

  function renderBrowserSnapshot(snap) {
    state.browserLastSnap = snap;
    const reader = document.getElementById("browser-reader");
    if (!reader) return;
    const linksHtml = (snap.links || []).slice(0, 14).map((lk) => `
      <button type="button" class="browser-link-btn" data-bnav="${esc(lk.href)}" title="${esc(lk.href)}">↗ ${esc(lk.text)}</button>
    `).join("");
    reader.innerHTML = `<div class="browser-page-card">
      <h4 class="browser-page-title">${esc(snap.title)}</h4>
      <div class="browser-page-meta">${esc(snap.url)} · HTTP ${snap.status_code} · ${snap.elapsed_ms} мс</div>
      <div class="browser-page-text">${esc(snap.text)}</div>
      ${linksHtml ? `<div class="browser-links">${linksHtml}</div>` : ""}
    </div>`;
    reader.scrollTop = 0;
  }

  function renderBrowserSearchText(query, output) {
    state.browserLastSnap = { url: `search:${query}`, title: `Поиск: ${query}`, text: output, links: [], status_code: 200, elapsed_ms: 0 };
    const reader = document.getElementById("browser-reader");
    if (!reader) return;
    // Turn plain URLs into clickable links
    const escaped = esc(output).replace(/(https?:\/\/[^\s<]+)/g, (u) => `<button type="button" class="browser-link-btn" data-bnav="${u}" style="display:inline;padding:0">${u}</button>`);
    reader.innerHTML = `<div class="browser-page-card">
      <h4 class="browser-page-title">Результаты поиска: ${esc(query)}</h4>
      <div class="browser-page-text">${escaped}</div>
    </div>`;
    reader.scrollTop = 0;
  }

  async function browserGo(rawInput, pushHist = true) {
    const inp = (rawInput ?? document.getElementById("browser-url-input").value).trim();
    if (!inp || !invoke) return;
    setRightTab("browser", true);
    document.getElementById("browser-url-input").value = inp;
    const reader = document.getElementById("browser-reader");
    const isUrl = /^https?:\/\//i.test(inp) || /^localhost(:\d+)?/i.test(inp) || /^127\.0\.0\.1/.test(inp) || (/^[^\s]+\.[^\s]{2,}$/.test(inp) && !inp.includes(" "));

    if (pushHist && state.browserHistory[state.browserHistory.length - 1] !== inp) {
      state.browserHistory.push(inp);
      if (state.browserHistory.length > 25) state.browserHistory.shift();
      document.getElementById("browser-back-btn").disabled = state.browserHistory.length < 2;
    }

    reader.innerHTML = `<div class="browser-empty">Загрузка <strong>${esc(inp)}</strong>...</div>`;
    appendTermLog("agent", "wait", `BROWSER ▶ ${isUrl ? "fetch" : "search"}`, inp);

    try {
      if (isUrl) {
        const snap = await invoke("browser_fetch_page", { url: inp });
        document.getElementById("browser-url-input").value = snap.url;
        renderBrowserSnapshot(snap);
        if (state.browserMode === "frame") {
          document.getElementById("browser-frame").src = snap.url;
        }
        appendTermLog("agent", snap.status_code < 400 ? "ok" : "err", `BROWSER ✓ ${snap.status_code} · ${snap.elapsed_ms} мс`, snap.title);
      } else {
        state.browserLastQuery = inp;
        const res = await invoke("browser_search_web", { query: inp });
        renderBrowserSearchText(inp, res.output);
        appendTermLog("agent", res.ok ? "ok" : "err", `BROWSER ${res.ok ? "✓" : "✕"} ${res.elapsed_ms} мс`, res.output.slice(0, 300));
      }
    } catch (err) {
      reader.innerHTML = `<div class="browser-page-card"><h4 class="browser-page-title">Ошибка загрузки</h4><div class="browser-page-text">${esc(err)}</div></div>`;
      appendTermLog("agent", "err", "BROWSER ✕ ошибка", String(err));
    }
  }

  /* ================= NATIVE FOLDER BROWSE ================= */
  async function browseWorkspaceFolder(applyImmediately = true) {
    if (!invoke) return null;
    try {
      const picked = await invoke("pick_workspace_folder", { initialDir: state.cfg?.workspace || null });
      if (!picked) return null;
      if (applyImmediately && state.cfg) {
        state.cfg.workspace = picked;
        const saved = await invoke("save_config", { cfg: state.cfg });
        if (saved) state.cfg = saved;
        updateHeaderLabels();
        refreshFileTree();
        appendTermLog("agent", "ok", "WORKSPACE ▶ изменена папка", picked);
      }
      return picked;
    } catch (err) {
      appendTermLog("agent", "err", "WORKSPACE ✕ ошибка выбора", String(err));
      return null;
    }
  }

  /* ================= POPOVERS: PROVIDER, MODEL, PERMISSIONS ================= */
  function closeAllPopovers() {
    document.getElementById("provider-popover")?.classList.add("hidden");
    document.getElementById("provider-pill")?.setAttribute("aria-expanded", "false");
    document.getElementById("model-popover")?.classList.add("hidden");
    document.getElementById("model-selector-pill")?.setAttribute("aria-expanded", "false");
    document.getElementById("perm-popover")?.classList.add("hidden");
    document.getElementById("perm-pill")?.setAttribute("aria-expanded", "false");
  }

  function renderProviderPopover() {
    const list = document.getElementById("popover-list");
    if (!list || !state.cfg) return;
    const activeId = state.cfg.active_provider_id;
    list.innerHTML = (state.cfg.providers || []).map((p) => {
      const isAct = p.id === activeId;
      const badge = p.is_builtin ? "" : '<span class="prov-badge custom">Custom</span>';
      return `<button type="button" class="popover-item ${isAct ? "active" : ""}" data-switch-prov="${esc(p.id)}">
        <div class="popover-item-info">
          <div class="popover-item-top"><span class="popover-item-name">${esc(p.name)}</span>${badge}</div>
          <span class="popover-item-sub">${esc(KIND_LABELS[p.kind] || p.kind)} · ${esc(p.model || p.base_url)}</span>
        </div>
        ${SVG_CHECK}
      </button>`;
    }).join("");
  }

  function renderModelPopoverList() {
    const listEl = document.getElementById("model-popover-list");
    const inputEl = document.getElementById("model-search-input");
    const p = getActiveProvider();
    if (!listEl || !p) return;
    const q = (inputEl?.value || "").trim();
    const qLow = q.toLowerCase();
    const cached = Array.isArray(modelCache[p.id]) ? modelCache[p.id] : [];
    const pool = [...new Set([...(p.model ? [p.model] : []), ...cached])];
    const filtered = qLow ? pool.filter((m) => m.toLowerCase().includes(qLow)) : pool;

    let html = "";
    if (q && !pool.some((m) => m === q)) {
      html += `<button type="button" class="popover-item" data-pick-header-model="${esc(q)}">
        <div class="popover-item-info">
          <span class="popover-item-name mono">Использовать «${esc(q)}»</span>
          <span class="popover-item-sub">Нажмите Enter или кликните</span>
        </div>
      </button>`;
    }
    html += filtered.slice(0, 80).map((m) => `
      <button type="button" class="popover-item ${m === p.model ? "active" : ""}" data-pick-header-model="${esc(m)}">
        <div class="popover-item-info"><span class="popover-item-name mono">${esc(m)}</span></div>
        ${SVG_CHECK}
      </button>
    `).join("");
    listEl.innerHTML = html || '<div class="muted" style="padding:10px;text-align:center">Список пуст — нажмите ↻ или введите имя модели</div>';
  }

  async function refreshModelsForHeader() {
    const p = getActiveProvider();
    const statusEl = document.getElementById("model-popover-status");
    if (!p || !invoke) return;
    statusEl.textContent = `Загрузка моделей из ${p.name}...`;
    try {
      const list = await invoke("detect_ollama_models", {
        baseUrl: p.base_url, apiKey: p.api_key || null, kind: p.kind || "openai", customHeaders: p.custom_headers || null,
      });
      modelCache[p.id] = list;
      saveModelCache();
      statusEl.textContent = `Доступно моделей: ${list.length} (${p.name})`;
      renderModelPopoverList();
    } catch (err) {
      statusEl.textContent = String(err);
      renderModelPopoverList();
    }
  }

  async function selectHeaderModel(modelName) {
    const p = getActiveProvider();
    const name = String(modelName || "").trim();
    if (!p || !name || !invoke) return;
    p.model = name;
    state.cfg.model = name;
    closeAllPopovers();
    updateHeaderLabels();
    try {
      const saved = await invoke("save_config", { cfg: state.cfg });
      if (saved) state.cfg = saved;
    } catch {}
    updateHeaderLabels();
    appendTermLog("agent", "ok", "MODEL ▶ переключена", `${p.name} · ${name}`);
  }

  async function quickSwitchProvider(provId) {
    if (!state.cfg || !invoke) return;
    const target = state.cfg.providers.find((p) => p.id === provId);
    if (!target) return;
    state.cfg.active_provider_id = target.id;
    state.cfg.provider = target.id;
    state.cfg.base_url = target.base_url;
    state.cfg.api_key = target.api_key;
    state.cfg.model = target.model;
    closeAllPopovers();
    updateHeaderLabels();
    try {
      const saved = await invoke("save_config", { cfg: state.cfg });
      if (saved) state.cfg = saved;
    } catch {}
    updateHeaderLabels();
    checkProviderStatus();
  }

  async function setPermissionMode(mode) {
    if (!state.cfg || !invoke) return;
    state.cfg.permission_mode = mode;
    if (mode === "ask") invoke("reset_session_approvals").catch(() => {});
    closeAllPopovers();
    updatePermissionUI();
    try {
      const saved = await invoke("save_config", { cfg: state.cfg });
      if (saved) state.cfg = saved;
    } catch {}
    appendTermLog("agent", "ok", "PERMISSIONS ▶ режим", PERM_LABELS[mode] || mode);
  }

  /* ================= 2-COLUMN SETTINGS MODAL ================= */
  function showToast(elId, text) {
    const el = document.getElementById(elId);
    if (!el) return;
    el.textContent = text;
    el.classList.remove("hidden");
    clearTimeout(state.toastTimer);
    state.toastTimer = setTimeout(() => el.classList.add("hidden"), 2000);
  }

  function setHealthPill(mode, text) {
    const pill = document.getElementById("prov-health-pill");
    if (!pill) return;
    pill.className = `health-pill ${mode}`;
    pill.textContent = text;
  }

  function renderDetectedModelsSettings() {
    const wrap = document.getElementById("detected-models-wrap");
    const box = document.getElementById("detected-models");
    const filter = (document.getElementById("detected-filter")?.value || "").trim().toLowerCase();
    if (!state.detectedList.length) { wrap.classList.add("hidden"); return; }
    wrap.classList.remove("hidden");
    const items = filter ? state.detectedList.filter((m) => m.toLowerCase().includes(filter)) : state.detectedList;
    box.innerHTML = items.slice(0, 60).map((m) => `<button type="button" class="det-chip" data-pick-model="${esc(m)}">${esc(m)}</button>`).join("") || '<span class="muted">Нет совпадений</span>';
  }

  function flushCurrentProviderDraft() {
    if (!state.formBound || state.selectedNav === "__agent__") return;
    const p = state.draftProviders.find((x) => x.id === state.selectedNav);
    if (!p) return;
    const urlEl = document.getElementById("cfg-url");
    const keyEl = document.getElementById("cfg-key");
    const cleanUrl = cleanBaseUrlClient(urlEl.value);
    const { cleaned: cleanKey } = cleanApiKeyClient(keyEl.value);
    urlEl.value = cleanUrl;
    keyEl.value = cleanKey;
    p.name = document.getElementById("cfg-name").value.trim() || "Custom Provider";
    p.kind = document.getElementById("cfg-kind").value || "openai";
    p.base_url = cleanUrl;
    p.api_key = cleanKey;
    p.model = document.getElementById("cfg-model").value.trim();
    p.custom_headers = document.getElementById("cfg-headers").value;
  }

  function renderSettingsNav() {
    const list = document.getElementById("prov-list");
    if (!list) return;
    const activeId = state.cfg?.active_provider_id;
    list.innerHTML = state.draftProviders.map((p) => {
      const isSelected = state.selectedNav === p.id;
      const isActive = p.id === activeId;
      const badge = p.is_builtin ? "" : '<span class="prov-badge custom">Custom</span>';
      return `<button type="button" class="prov-item ${isSelected ? "selected" : ""} ${isActive ? "is-active-prov" : ""}" data-select-prov="${esc(p.id)}" title="${esc(p.base_url)}">
        <span class="prov-dot" title="${isActive ? "Активный провайдер" : ""}"></span>
        <div class="prov-item-text">
          <div class="prov-item-top"><span class="prov-item-name">${esc(p.name)}</span>${badge}</div>
          <span class="prov-item-sub">${esc(KIND_LABELS[p.kind] || p.kind)} · ${esc(p.model || "—")}</span>
        </div>
      </button>`;
    }).join("");
    document.getElementById("nav-agent-btn")?.classList.toggle("selected", state.selectedNav === "__agent__");
  }

  function renderSettingsPane() {
    const provPane = document.getElementById("set-pane-provider");
    const agentPane = document.getElementById("set-pane-agent");
    if (state.selectedNav === "__agent__") {
      provPane.classList.add("hidden");
      agentPane.classList.remove("hidden");
      document.getElementById("cfg-ws").value = state.cfg.workspace || "";
      document.getElementById("cfg-perm").value = state.cfg.permission_mode || "ask";
      document.getElementById("cfg-steps").value = state.cfg.max_steps || 8;
      document.getElementById("cfg-temp").value = state.cfg.temperature ?? 0.2;
      document.getElementById("cfg-sys").value = state.cfg.system_prompt || "";
      renderSettingsNav();
      return;
    }

    agentPane.classList.add("hidden");
    provPane.classList.remove("hidden");
    const p = state.draftProviders.find((x) => x.id === state.selectedNav) || state.draftProviders[0];
    if (!p) return;
    state.selectedNav = p.id;

    document.getElementById("prov-editor-title").textContent = p.name;
    const badge = document.getElementById("prov-editor-badge");
    badge.textContent = p.is_builtin ? "Встроенный" : "Custom";
    badge.classList.toggle("custom", !p.is_builtin);

    document.getElementById("cfg-name").value = p.name;
    document.getElementById("cfg-kind").value = p.kind || "openai";
    document.getElementById("cfg-url").value = p.base_url;
    document.getElementById("cfg-key").value = p.api_key;
    document.getElementById("cfg-key").type = "password";
    showKeyWarn("");
    document.getElementById("cfg-model").value = p.model;
    document.getElementById("cfg-headers").value = p.custom_headers || "";
    state.detectedList = [];
    document.getElementById("detected-models-wrap").classList.add("hidden");
    document.getElementById("detected-models-msg").textContent = "";
    document.getElementById("delete-prov-btn").classList.toggle("hidden", p.is_builtin);
    setHealthPill("idle", "Нажмите для проверки подключения");
    state.formBound = true;
    renderSettingsNav();
  }

  function openSettings(opts = {}) {
    if (!state.cfg) return;
    closeAllPopovers();
    state.formBound = false;
    state.draftProviders = cloneProviders(state.cfg.providers);
    if (opts.tab === "agent") state.selectedNav = "__agent__";
    else if (opts.providerId) state.selectedNav = opts.providerId;
    else state.selectedNav = state.cfg.active_provider_id || state.draftProviders[0]?.id || "ollama";
    document.getElementById("settings-modal").classList.remove("hidden");
    if (opts.createCustom) addCustomProviderDraft(true);
    else renderSettingsPane();
  }

  function addCustomProviderDraft(skipFlush = false) {
    if (!skipFlush) flushCurrentProviderDraft();
    const id = `custom_${Date.now()}`;
    state.draftProviders.push({
      id, name: "Мой провайдер", kind: "openai", base_url: "http://localhost:8000/v1",
      api_key: "", model: "", custom_headers: "", is_builtin: false,
    });
    state.selectedNav = id;
    renderSettingsPane();
    document.querySelector(`#prov-list [data-select-prov="${id}"]`)?.scrollIntoView({ block: "nearest" });
    const nameEl = document.getElementById("cfg-name");
    nameEl.focus(); nameEl.select();
  }

  async function saveProviders(activateSelected) {
    if (!state.cfg || !invoke) return;
    flushCurrentProviderDraft();
    const nextCfg = { ...state.cfg, providers: cloneProviders(state.draftProviders) };
    if (activateSelected && state.selectedNav !== "__agent__") nextCfg.active_provider_id = state.selectedNav;
    const saved = await invoke("save_config", { cfg: nextCfg });
    state.cfg = saved;
    state.draftProviders = cloneProviders(saved.providers);
    updateHeaderLabels();
    renderSettingsPane();
    showToast("save-toast", activateSelected ? "Сохранено и активировано" : "Сохранено");
    if (activateSelected || state.selectedNav === state.cfg.active_provider_id) checkProviderStatus();
  }

  async function deleteSelectedProvider() {
    if (state.selectedNav === "__agent__") return;
    const target = state.draftProviders.find((p) => p.id === state.selectedNav);
    if (!target || target.is_builtin) return;
    state.draftProviders = state.draftProviders.filter((p) => p.id !== target.id);
    const wasActive = state.cfg.active_provider_id === target.id;
    const nextActive = wasActive
      ? (state.draftProviders.find((p) => p.id === "ollama")?.id || state.draftProviders[0]?.id || "")
      : state.cfg.active_provider_id;
    const saved = await invoke("save_config", { cfg: { ...state.cfg, active_provider_id: nextActive, providers: cloneProviders(state.draftProviders) } });
    state.cfg = saved;
    state.draftProviders = cloneProviders(saved.providers);
    state.selectedNav = saved.active_provider_id || state.draftProviders[0]?.id || "__agent__";
    updateHeaderLabels(); renderSettingsPane(); showToast("save-toast", "Удалено");
    if (wasActive) checkProviderStatus();
  }

  async function saveAgentSettings() {
    if (!state.cfg || !invoke) return;
    const nextCfg = {
      ...state.cfg,
      workspace: document.getElementById("cfg-ws").value.trim() || state.cfg.workspace,
      permission_mode: document.getElementById("cfg-perm").value || "ask",
      max_steps: Math.max(1, Math.min(16, Number(document.getElementById("cfg-steps").value) || 8)),
      temperature: Math.max(0, Math.min(2, Number(document.getElementById("cfg-temp").value) || 0.2)),
      system_prompt: document.getElementById("cfg-sys").value,
      providers: cloneProviders(state.draftProviders),
    };
    const saved = await invoke("save_config", { cfg: nextCfg });
    state.cfg = saved;
    updateHeaderLabels(); refreshFileTree(); showToast("agent-save-toast", "Сохранено");
  }

  /* ================= SESSIONS & TIMELINE ================= */
  function activeSession() {
    let s = state.sessions.find((x) => x.id === state.activeId);
    if (!s) {
      s = { id: `s_${Date.now()}`, title: "Новый чат", items: [] };
      state.sessions.unshift(s);
      state.activeId = s.id;
    }
    return s;
  }

  function persistSessions() {
    if (invoke) invoke("save_sessions", { sessions: state.sessions.slice(0, 40) }).catch(() => {});
  }

  function renderSessions() {
    document.getElementById("session-list").innerHTML = state.sessions.map((s) => `
      <div class="session-item ${s.id === state.activeId ? "active" : ""}" data-sid="${s.id}">
        <span class="session-title" title="${esc(s.title)}">${esc(s.title)}</span>
        <button type="button" class="session-del" data-del-sid="${s.id}" title="Удалить чат">${SVG_X}</button>
      </div>
    `).join("");
  }

  function renderWelcome() {
    return `<div class="hero-welcome">
      <h2>Rust Harness</h2>
      <p>Локальный ИИ-агент на 100% безопасном Rust + Tokio + Streaming SSE.<br/>С селектором моделей, режимом разрешений, живым терминалом, браузером и выбором папок.</p>
      <div class="hero-chips">
        <button type="button" class="btn-secondary" data-quick="/sys">/sys — Сводка ПК</button>
        <button type="button" class="btn-secondary" data-quick="/ls">/ls — Файлы папки</button>
        <button type="button" class="btn-secondary" data-quick="/tree">/tree — Дерево проекта</button>
        <button type="button" class="btn-secondary" data-quick="/browse rust tauri">/browse — Веб-поиск</button>
        <button type="button" class="btn-primary" id="hero-settings-btn">Настроить провайдер</button>
      </div>
    </div>`;
  }

  function makeToolCardHtml(tc) {
    const dotCls = tc.status === "run" ? "run" : tc.ok ? "ok" : "err";
    const msLabel = tc.elapsed_ms !== undefined ? `${tc.elapsed_ms} мс` : "выполняется...";
    return `<div class="tool-card" data-tid="${esc(tc.id || "")}">
      <div class="tool-card-head">
        <span><span class="tool-dot ${dotCls}"></span><span class="tool-name">${esc(tc.name)}</span></span>
        <span class="muted">${msLabel}</span>
      </div>
      <pre class="tool-output">${esc(tc.output || "")}</pre>
    </div>`;
  }

  function makeApprovalCardHtml(ap) {
    const argsStr = typeof ap.args === "string" ? ap.args : JSON.stringify(ap.args || {}, null, 2);
    const footer = ap.decided
      ? `<span class="approval-status ${ap.allowed ? "ok" : "err"}">${ap.allowed ? (ap.session ? "✓ Разрешено для всего чата" : "✓ Разрешено") : "✕ Отклонено"}</span>`
      : `<div class="approval-actions">
          <button type="button" class="btn-primary sm" data-apr-id="${esc(ap.approval_id)}" data-apr-act="allow">Разрешить</button>
          <button type="button" class="btn-secondary sm" data-apr-id="${esc(ap.approval_id)}" data-apr-act="session">Всегда в чате</button>
          <button type="button" class="btn-danger sm" data-apr-id="${esc(ap.approval_id)}" data-apr-act="deny">Отклонить</button>
        </div>`;
    return `<div class="approval-card" data-apr-card="${esc(ap.approval_id)}">
      <div class="approval-head">
        <span>Требуется разрешение: <code>${esc(ap.name)}</code></span>
        <span class="muted">Спрашивать</span>
      </div>
      <pre class="approval-args">${esc(argsStr)}</pre>
      ${footer}
    </div>`;
  }

  function makeErrorCardHtml(it) {
    return `<div class="msg-error-card">
      <div class="msg-error-head">${SVG_ERR}<div>${esc(it.content).replace(/\n/g, "<br/>")}</div></div>
      <div class="msg-error-actions">
        <button type="button" class="btn-secondary sm" data-retry-prompt="${esc(it.retryPrompt || "")}">Повторить запрос</button>
        <button type="button" class="btn-secondary sm" data-open-settings="true">Открыть настройки</button>
      </div>
    </div>`;
  }

  function renderTimeline() {
    const s = activeSession();
    const el = document.getElementById("timeline");
    if (!s.items.length) {
      el.innerHTML = renderWelcome();
      document.getElementById("hero-settings-btn")?.addEventListener("click", () => openSettings());
      return;
    }
    el.innerHTML = s.items.map((it) => {
      if (it.kind === "tool") return `<div class="msg-row assistant">${makeToolCardHtml(it)}</div>`;
      if (it.kind === "approval") return `<div class="msg-row assistant">${makeApprovalCardHtml(it)}</div>`;
      if (it.kind === "error") return `<div class="msg-row assistant"><span class="msg-meta">Ошибка подключения</span>${makeErrorCardHtml(it)}</div>`;
      const roleLbl = it.role === "user" ? "Вы" : "Rust Harness";
      return `<div class="msg-row ${it.role}">
        <span class="msg-meta">${roleLbl}</span>
        <div class="msg-bubble">${it.role === "user" ? esc(it.content).replace(/\n/g, "<br/>") : renderMd(it.content)}</div>
      </div>`;
    }).join("");
    el.scrollTop = el.scrollHeight;
  }

  function syncSendBtn() {
    const inp = document.getElementById("prompt-input");
    const btn = document.getElementById("send-btn");
    if (!inp || !btn) return;
    btn.disabled = state.busy || !inp.value.trim();
  }

  function showStats(tpsText, msText) {
    const st = document.getElementById("sb-stats");
    if (!st) return;
    st.textContent = `${tpsText} · ${msText}`;
    st.classList.remove("hidden");
  }

  function appendUserMessage(text) {
    const s = activeSession();
    if (s.items.length === 0) s.title = text.slice(0, 36);
    s.items.push({ kind: "msg", role: "user", content: text });
    state.lastUserPrompt = text;
    renderSessions(); renderTimeline(); persistSessions();
  }

  function ensureAssistantBubble() {
    if (state.activeBubbleEl) return state.activeBubbleEl;
    const tl = document.getElementById("timeline");
    const row = document.createElement("div");
    row.className = "msg-row assistant";
    row.innerHTML = '<span class="msg-meta">Rust Harness</span><div class="msg-bubble"></div>';
    tl.appendChild(row);
    state.activeBubbleEl = row.querySelector(".msg-bubble");
    state.activeRawText = "";
    return state.activeBubbleEl;
  }

  function flushDelta() {
    state.rafScheduled = false;
    if (!state.pendingDelta) return;
    const el = ensureAssistantBubble();
    state.activeRawText += state.pendingDelta;
    state.pendingDelta = "";
    el.innerHTML = renderMd(state.activeRawText);
    document.getElementById("timeline").scrollTop = document.getElementById("timeline").scrollHeight;
  }

  function setBusy(on) {
    state.busy = on;
    document.getElementById("stop-btn").classList.toggle("hidden", !on);
    document.getElementById("send-btn").classList.toggle("hidden", on);
    document.getElementById("sb-status").textContent = on ? "Выполняется..." : "Готов";
    syncSendBtn();
  }

  async function submitPrompt(overrideText = null) {
    const inp = document.getElementById("prompt-input");
    const text = (overrideText !== null ? overrideText : inp.value).trim();
    if (!text || state.busy) return;
    if (overrideText === null) { inp.value = ""; inp.style.height = "auto"; }
    syncSendBtn();
    appendUserMessage(text);

    if (text.startsWith("/")) {
      const t0 = performance.now();
      appendTermLog("agent", "wait", `SLASH ▶ ${text.split(/\s+/)[0]}`, text);
      try {
        const [name, res] = await invoke("execute_slash", { workspace: state.cfg.workspace, input: text });
        const s = activeSession();
        s.items.push({ kind: "tool", id: `slash_${Date.now()}`, name, ok: res.ok, output: res.output, elapsed_ms: res.elapsed_ms });
        renderTimeline(); persistSessions();
        const ms = Math.round(performance.now() - t0);
        showStats("local", `${ms} мс`);
        appendTermLog("agent", res.ok ? "ok" : "err", `${name} ${res.ok ? "✓" : "✕"} ${res.elapsed_ms} мс`, res.output.slice(0, 600));
        if (name === "browser_fetch" || name === "browser_open") {
          renderBrowserSnapshot({ url: text.split(/\s+/).slice(1).join(" "), title: name, text: res.output, links: [], status_code: res.ok ? 200 : 500, elapsed_ms: res.elapsed_ms });
        } else if (name === "browser_search" && res.ok) {
          renderBrowserSearchText(text.split(/\s+/).slice(1).join(" "), res.output);
        }
      } catch (err) {
        appendTermLog("agent", "err", "SLASH ✕ ошибка", String(err));
      }
      return;
    }

    setBusy(true);
    state.activeBubbleEl = null;
    state.activeRawText = "";
    state.pendingDelta = "";
    state.toolCards.clear();

    const s = activeSession();
    const apiMessages = s.items.filter((it) => it.kind === "msg").slice(-20).map((it) => ({ role: it.role, content: it.content }));

    try {
      await invoke("run_agent_turn", { req: { mode: state.mode, workspace: state.cfg.workspace, messages: apiMessages } });
    } catch (err) {
      setBusy(false);
      setProviderDot("offline", "Ошибка запроса");
      s.items.push({ kind: "error", content: String(err), retryPrompt: text });
      renderTimeline();
    }
  }

  async function refreshFileTree() {
    if (!invoke || !state.cfg?.workspace) return;
    document.getElementById("ws-label").textContent = state.cfg.workspace;
    document.getElementById("sb-ws-label").textContent = state.cfg.workspace;
    document.getElementById("tree-dir-name").textContent = state.cfg.workspace.split(/[\\/]/).pop() || state.cfg.workspace;
    try {
      const nodes = await invoke("list_workspace_dir", { dir: state.cfg.workspace });
      document.getElementById("file-tree").innerHTML = nodes.map((n) => `
        <button type="button" class="tree-row" data-fpath="${esc(n.path)}" data-isdir="${n.is_dir}" title="${esc(n.path)}">
          ${n.is_dir ? SVG_FOLDER : SVG_FILE}
          <span>${esc(n.name)}</span>
        </button>
      `).join("") || '<div class="muted" style="padding:8px">Папка пуста</div>';
    } catch (err) {
      document.getElementById("file-tree").innerHTML = `<div class="muted" style="padding:8px">${esc(err)}</div>`;
    }
  }

  function openThemes() {
    window.RustSuiteThemes.renderGallery(document.getElementById("hr-theme-gallery"), state.theme, (id) => {
      applyTheme(id);
      window.RustSuiteThemes.saveShared(invoke, id);
    });
    document.getElementById("themes-modal").classList.remove("hidden");
  }

  async function runTerm(cmd) {
    appendTermLog("ps", "wait", `PS> ${cmd}`, "");
    const res = await invoke("run_terminal_command", { workspace: state.cfg.workspace, command: cmd });
    appendTermLog("ps", res.ok ? "ok" : "err", `PS ${res.ok ? "✓" : "✕"} ${res.elapsed_ms} мс`, res.output);
  }

  function applyPaneSizes() {
    const sb = document.getElementById("harness-sidebar");
    const dr = document.getElementById("term-drawer");
    if (sb) sb.style.width = `${Math.max(180, Math.min(380, state.sideW))}px`;
    if (dr) dr.style.width = `${Math.max(280, Math.min(580, state.termW))}px`;
  }

  function bindSplitters() {
    const left = document.getElementById("split-left");
    const right = document.getElementById("split-right");
    left?.addEventListener("pointerdown", (ev) => {
      ev.preventDefault(); left.classList.add("dragging");
      const sx = ev.clientX, sw = state.sideW;
      const onMove = (m) => { state.sideW = Math.max(180, Math.min(380, sw + (m.clientX - sx))); applyPaneSizes(); };
      const onUp = () => { left.classList.remove("dragging"); localStorage.setItem("hr_side_w", String(state.sideW)); window.removeEventListener("pointermove", onMove); window.removeEventListener("pointerup", onUp); };
      window.addEventListener("pointermove", onMove); window.addEventListener("pointerup", onUp);
    });
    right?.addEventListener("pointerdown", (ev) => {
      ev.preventDefault(); right.classList.add("dragging");
      const sx = ev.clientX, sw = state.termW;
      const onMove = (m) => { state.termW = Math.max(280, Math.min(580, sw - (m.clientX - sx))); applyPaneSizes(); };
      const onUp = () => { right.classList.remove("dragging"); localStorage.setItem("hr_term_w", String(state.termW)); window.removeEventListener("pointermove", onMove); window.removeEventListener("pointerup", onUp); };
      window.addEventListener("pointermove", onMove); window.addEventListener("pointerup", onUp);
    });
  }

  function bindEvents() {
    // Workspace browse buttons
    document.getElementById("ws-pill").addEventListener("click", () => browseWorkspaceFolder(true));
    document.getElementById("sb-ws").addEventListener("click", () => browseWorkspaceFolder(true));
    document.getElementById("browse-files-btn").addEventListener("click", () => browseWorkspaceFolder(true));
    document.getElementById("browse-ws-btn").addEventListener("click", async () => {
      const picked = await browseWorkspaceFolder(false);
      if (picked) document.getElementById("cfg-ws").value = picked;
    });

    // Provider popover
    document.getElementById("provider-pill").addEventListener("click", (ev) => {
      ev.stopPropagation();
      const pop = document.getElementById("provider-popover");
      const open = pop.classList.contains("hidden");
      closeAllPopovers();
      if (open) {
        renderProviderPopover();
        pop.classList.remove("hidden");
        ev.currentTarget.setAttribute("aria-expanded", "true");
      }
    });
    document.getElementById("popover-list").addEventListener("click", (ev) => {
      const btn = ev.target.closest("[data-switch-prov]");
      if (btn) quickSwitchProvider(btn.dataset.switchProv);
    });
    document.getElementById("popover-manage-btn").addEventListener("click", () => openSettings({ createCustom: true }));

    // Model selector popover
    const openModelPop = () => {
      const pop = document.getElementById("model-popover");
      const open = pop.classList.contains("hidden");
      closeAllPopovers();
      if (open) {
        const p = getActiveProvider();
        document.getElementById("model-search-input").value = "";
        const cached = p && Array.isArray(modelCache[p.id]) ? modelCache[p.id] : [];
        document.getElementById("model-popover-status").textContent = cached.length
          ? `Кэш: ${cached.length} моделей (${p.name})`
          : "Нажмите ↻ для загрузки списка или введите модель вручную";
        renderModelPopoverList();
        pop.classList.remove("hidden");
        document.getElementById("model-selector-pill").setAttribute("aria-expanded", "true");
        document.getElementById("model-search-input").focus();
        if (p && !cached.length) refreshModelsForHeader();
      }
    };
    document.getElementById("model-selector-pill").addEventListener("click", (ev) => { ev.stopPropagation(); openModelPop(); });
    document.getElementById("sb-model").addEventListener("click", (ev) => { ev.stopPropagation(); openModelPop(); });
    document.getElementById("model-search-input").addEventListener("input", renderModelPopoverList);
    document.getElementById("model-search-input").addEventListener("keydown", (ev) => {
      if (ev.key === "Enter") {
        ev.preventDefault();
        const val = ev.target.value.trim();
        if (val) selectHeaderModel(val);
      }
    });
    document.getElementById("model-refresh-btn").addEventListener("click", refreshModelsForHeader);
    document.getElementById("model-popover-list").addEventListener("click", (ev) => {
      const btn = ev.target.closest("[data-pick-header-model]");
      if (btn) selectHeaderModel(btn.dataset.pickHeaderModel);
    });

    // Permissions popover (composer + status bar)
    const togglePermPop = (ev) => {
      ev.stopPropagation();
      const pop = document.getElementById("perm-popover");
      const open = pop.classList.contains("hidden");
      closeAllPopovers();
      if (open) {
        updatePermissionUI();
        pop.classList.remove("hidden");
        document.getElementById("perm-pill").setAttribute("aria-expanded", "true");
      }
    };
    document.getElementById("perm-pill").addEventListener("click", togglePermPop);
    document.getElementById("sb-perm").addEventListener("click", togglePermPop);
    document.querySelectorAll(".perm-opt").forEach((btn) => {
      btn.addEventListener("click", () => setPermissionMode(btn.dataset.perm));
    });

    document.addEventListener("click", (ev) => {
      if (!ev.target.closest(".switcher-wrap") && !ev.target.closest("#sb-model") && !ev.target.closest("#sb-perm")) {
        closeAllPopovers();
      }
    });

    // Header actions
    document.getElementById("open-settings-btn").addEventListener("click", () => openSettings());
    document.getElementById("open-themes-btn").addEventListener("click", openThemes);
    document.getElementById("suite-tm-btn").addEventListener("click", () => invoke("launch_suite_app", { app: "taskmgr" }).catch(() => {}));
    document.getElementById("toggle-term-btn").addEventListener("click", (ev) => {
      const dr = document.getElementById("term-drawer");
      const sp = document.getElementById("split-right");
      const collapsed = dr.classList.toggle("collapsed");
      sp?.classList.toggle("hidden", collapsed);
      ev.currentTarget.classList.toggle("active", !collapsed);
    });

    // Right drawer tabs & terminal filters
    document.querySelectorAll("[data-rtab]").forEach((btn) => {
      btn.addEventListener("click", () => setRightTab(btn.dataset.rtab));
    });
    document.getElementById("sb-browser").addEventListener("click", () => setRightTab("browser", true));
    document.querySelectorAll("[data-tfilter]").forEach((btn) => {
      btn.addEventListener("click", () => {
        state.termFilter = btn.dataset.tfilter;
        document.querySelectorAll("[data-tfilter]").forEach((b) => b.classList.toggle("active", b === btn));
        renderTermLogs();
      });
    });

    // Browser controls
    const bUrl = document.getElementById("browser-url-input");
    document.getElementById("browser-go-btn").addEventListener("click", () => browserGo());
    bUrl.addEventListener("keydown", (ev) => { if (ev.key === "Enter") browserGo(); });
    document.getElementById("browser-reload-btn").addEventListener("click", () => browserGo(bUrl.value, false));
    document.getElementById("browser-back-btn").addEventListener("click", () => {
      if (state.browserHistory.length >= 2) {
        state.browserHistory.pop();
        const prev = state.browserHistory[state.browserHistory.length - 1];
        document.getElementById("browser-back-btn").disabled = state.browserHistory.length < 2;
        browserGo(prev, false);
      }
    });
    document.querySelectorAll("[data-bmode]").forEach((btn) => {
      btn.addEventListener("click", () => setBrowserMode(btn.dataset.bmode));
    });
    document.getElementById("browser-native-btn").addEventListener("click", () => {
      const target = bUrl.value.trim() || "https://tauri.app";
      invoke("open_native_browser_window", { url: target }).catch((err) => appendTermLog("agent", "err", "WEBVIEW ✕ ошибка", String(err)));
    });
    document.getElementById("browser-send-chat-btn").addEventListener("click", () => {
      if (!state.browserLastSnap) return;
      const pInput = document.getElementById("prompt-input");
      const snippet = `[Контекст браузера: ${state.browserLastSnap.title} (${state.browserLastSnap.url})]\n${state.browserLastSnap.text.slice(0, 1200)}\n\n`;
      pInput.value = snippet + pInput.value;
      pInput.focus();
      syncSendBtn();
    });
    document.getElementById("browser-reader").addEventListener("click", (ev) => {
      const linkBtn = ev.target.closest("[data-bnav]");
      if (linkBtn) { browserGo(linkBtn.dataset.bnav); return; }
      const qk = ev.target.closest("[data-bquick]");
      if (qk) browserGo(qk.dataset.bquick);
    });

    // Sidebar tabs
    document.querySelectorAll("[data-stab]").forEach((btn) => {
      btn.addEventListener("click", () => {
        document.querySelectorAll("[data-stab]").forEach((b) => b.classList.toggle("active", b === btn));
        document.getElementById("stab-chats").classList.toggle("active", btn.dataset.stab === "chats");
        document.getElementById("stab-files").classList.toggle("active", btn.dataset.stab === "files");
        if (btn.dataset.stab === "files") refreshFileTree();
      });
    });

    document.getElementById("new-chat-btn").addEventListener("click", () => {
      const s = { id: `s_${Date.now()}`, title: "Новый чат", items: [] };
      state.sessions.unshift(s); state.activeId = s.id;
      document.getElementById("sb-stats").classList.add("hidden");
      invoke("reset_session_approvals").catch(() => {});
      renderSessions(); renderTimeline(); persistSessions();
    });
    document.getElementById("export-md-btn").addEventListener("click", () => {
      const s = activeSession();
      const md = s.items.map((it) => it.kind === "tool" ? `### Tool: ${it.name}\n\`\`\`\n${it.output}\n\`\`\`` : `### ${it.role === "user" ? "Вы" : "Rust Harness"}\n${it.content}`).join("\n\n");
      const a = document.createElement("a");
      a.href = URL.createObjectURL(new Blob([md], { type: "text/markdown" }));
      a.download = "harness-chat.md"; a.click();
    });
    document.getElementById("session-list").addEventListener("click", (ev) => {
      const del = ev.target.closest("[data-del-sid]");
      if (del) {
        ev.stopPropagation();
        state.sessions = state.sessions.filter((x) => x.id !== del.dataset.delSid);
        if (!state.sessions.length) state.activeId = null;
        else if (state.activeId === del.dataset.delSid) state.activeId = state.sessions[0].id;
        renderSessions(); renderTimeline(); persistSessions(); return;
      }
      const item = ev.target.closest("[data-sid]");
      if (!item) return;
      state.activeId = item.dataset.sid;
      renderSessions(); renderTimeline();
    });

    document.getElementById("refresh-files-btn").addEventListener("click", refreshFileTree);
    document.getElementById("file-tree").addEventListener("click", (ev) => {
      const row = ev.target.closest("[data-fpath]");
      if (!row) return;
      submitPrompt(row.dataset.isdir === "true" ? `/ls ${row.dataset.fpath}` : `/read ${row.dataset.fpath}`);
    });

    // Timeline interactions (quick chips, approval buttons, tool toggle, retry, copy)
    document.getElementById("timeline").addEventListener("click", async (ev) => {
      const aprBtn = ev.target.closest("[data-apr-id]");
      if (aprBtn) {
        const id = aprBtn.dataset.aprId;
        const act = aprBtn.dataset.aprAct;
        const allow = act === "allow" || act === "session";
        const allowSession = act === "session";
        const card = state.approvalCards.get(id);
        if (card) { card.decided = true; card.allowed = allow; card.session = allowSession; renderTimeline(); }
        appendTermLog("agent", allow ? "ok" : "err", `PERMISSION ${allow ? "✓ разрешено" : "✕ отклонено"}`, allowSession ? "Для всего чата" : "");
        invoke("respond_tool_approval", { approvalId: id, allow, allowSession }).catch(() => {});
        return;
      }
      const chip = ev.target.closest("[data-quick]");
      if (chip) { submitPrompt(chip.dataset.quick); return; }
      const retry = ev.target.closest("[data-retry-prompt]");
      if (retry) { const prompt = retry.dataset.retryPrompt || state.lastUserPrompt; if (prompt) submitPrompt(prompt); return; }
      if (ev.target.closest("[data-open-settings]")) { openSettings(); return; }
      const head = ev.target.closest(".tool-card-head");
      if (head) { head.nextElementSibling?.classList.toggle("hidden"); return; }
      const cp = ev.target.closest(".copy-code-btn");
      if (cp) {
        navigator.clipboard?.writeText(cp.closest(".code-head")?.nextElementSibling?.textContent || "");
        cp.textContent = "Скопировано!";
        setTimeout(() => { cp.textContent = "Копировать"; }, 1400);
      }
    });

    // Composer
    const pInput = document.getElementById("prompt-input");
    pInput.addEventListener("input", () => {
      pInput.style.height = "auto";
      pInput.style.height = `${Math.min(140, pInput.scrollHeight)}px`;
      syncSendBtn();
    });
    pInput.addEventListener("keydown", (ev) => {
      if (ev.key === "Enter" && !ev.shiftKey) { ev.preventDefault(); submitPrompt(); }
    });
    document.querySelectorAll(".slash-chip").forEach((chip) => {
      chip.addEventListener("click", () => { pInput.value = chip.dataset.insert || ""; pInput.focus(); syncSendBtn(); });
    });
    document.getElementById("send-btn").addEventListener("click", () => submitPrompt());
    document.getElementById("stop-btn").addEventListener("click", () => invoke("cancel_agent"));
    document.querySelectorAll("[data-mode]").forEach((b) => {
      b.addEventListener("click", () => {
        state.mode = b.dataset.mode;
        document.querySelectorAll("[data-mode]").forEach((x) => x.classList.toggle("active", x === b));
      });
    });

    // Terminal drawer input
    const tIn = document.getElementById("term-input");
    tIn.addEventListener("keydown", (ev) => {
      if (ev.key === "Enter") {
        const c = tIn.value.trim(); if (!c) return;
        state.termHist.push(c); state.termIdx = state.termHist.length; tIn.value = ""; runTerm(c);
      } else if (ev.key === "ArrowUp" && state.termIdx > 0) {
        state.termIdx--; tIn.value = state.termHist[state.termIdx];
      } else if (ev.key === "ArrowDown") {
        state.termIdx = Math.min(state.termHist.length, state.termIdx + 1); tIn.value = state.termHist[state.termIdx] || "";
      }
    });
    document.getElementById("term-clear-btn").addEventListener("click", () => { state.termLogs = []; renderTermLogs(); });

    // Settings dialog CRUD
    const closeSettings = () => { state.formBound = false; document.getElementById("settings-modal").classList.add("hidden"); };
    document.getElementById("settings-close").addEventListener("click", closeSettings);
    document.getElementById("settings-cancel").addEventListener("click", closeSettings);
    document.getElementById("agent-cancel-btn").addEventListener("click", closeSettings);
    document.getElementById("add-custom-prov-btn").addEventListener("click", () => addCustomProviderDraft(false));
    document.getElementById("prov-list").addEventListener("click", (ev) => {
      const item = ev.target.closest("[data-select-prov]"); if (!item) return;
      flushCurrentProviderDraft(); state.selectedNav = item.dataset.selectProv; renderSettingsPane();
    });
    document.getElementById("nav-agent-btn").addEventListener("click", () => {
      flushCurrentProviderDraft(); state.selectedNav = "__agent__"; renderSettingsPane();
    });
    document.getElementById("cfg-name").addEventListener("input", (ev) => {
      document.getElementById("prov-editor-title").textContent = ev.target.value.trim() || "Новый провайдер";
    });

    const sanitizeKeyField = () => {
      const inp = document.getElementById("cfg-key");
      const { cleaned, changed } = cleanApiKeyClient(inp.value);
      if (changed) {
        inp.value = cleaned;
        showKeyWarn("Лишние пробелы/кириллица удалены из ключа автоматически — при желании проверьте через иконку глаза.");
      } else showKeyWarn("");
      return cleaned;
    };
    document.getElementById("cfg-key").addEventListener("paste", () => setTimeout(sanitizeKeyField, 0));
    document.getElementById("cfg-key").addEventListener("blur", sanitizeKeyField);
    document.getElementById("toggle-key-vis").addEventListener("click", () => {
      const inp = document.getElementById("cfg-key");
      inp.type = inp.type === "password" ? "text" : "password";
    });

    document.getElementById("detect-models-btn").addEventListener("click", async () => {
      const msgEl = document.getElementById("detected-models-msg");
      const cleanUrl = cleanBaseUrlClient(document.getElementById("cfg-url").value);
      document.getElementById("cfg-url").value = cleanUrl;
      const cleanKey = sanitizeKeyField();
      msgEl.textContent = "Поиск моделей...";
      try {
        const list = await invoke("detect_ollama_models", {
          baseUrl: cleanUrl, apiKey: cleanKey || null,
          kind: document.getElementById("cfg-kind").value || "openai",
          customHeaders: document.getElementById("cfg-headers").value || null,
        });
        state.detectedList = list;
        if (state.selectedNav !== "__agent__") { modelCache[state.selectedNav] = list; saveModelCache(); }
        document.getElementById("detected-filter").value = "";
        msgEl.textContent = `Найдено моделей: ${list.length}`;
        renderDetectedModelsSettings();
      } catch (err) {
        state.detectedList = [];
        document.getElementById("detected-models-wrap").classList.add("hidden");
        msgEl.textContent = String(err);
      }
    });
    document.getElementById("detected-filter").addEventListener("input", renderDetectedModelsSettings);
    document.getElementById("detected-models").addEventListener("click", (ev) => {
      const c = ev.target.closest("[data-pick-model]");
      if (c) document.getElementById("cfg-model").value = c.dataset.pickModel;
    });

    document.getElementById("test-prov-btn").addEventListener("click", async () => {
      const cleanUrl = cleanBaseUrlClient(document.getElementById("cfg-url").value);
      document.getElementById("cfg-url").value = cleanUrl;
      const cleanKey = sanitizeKeyField();
      setHealthPill("checking", "Проверка подключения...");
      try {
        const res = await invoke("check_provider_health", {
          kind: document.getElementById("cfg-kind").value || "openai",
          baseUrl: cleanUrl, apiKey: cleanKey || null,
          customHeaders: document.getElementById("cfg-headers").value || null,
        });
        if (res?.ok) setHealthPill("ok", `✓ ${res.message} · ${res.latency_ms} мс`);
        else setHealthPill("err", `✕ ${res?.message || "Ошибка"} · ${res?.latency_ms ?? 0} мс`);
      } catch (err) { setHealthPill("err", `✕ ${String(err)}`); }
    });
    document.getElementById("save-prov-btn").addEventListener("click", () => saveProviders(false).catch(() => {}));
    document.getElementById("save-activate-prov-btn").addEventListener("click", () => saveProviders(true).catch(() => {}));
    document.getElementById("delete-prov-btn").addEventListener("click", () => deleteSelectedProvider().catch(() => {}));
    document.getElementById("save-agent-btn").addEventListener("click", () => saveAgentSettings().catch(() => {}));

    document.getElementById("themes-close").addEventListener("click", () => document.getElementById("themes-modal").classList.add("hidden"));
    ["settings-modal", "themes-modal"].forEach((id) => {
      document.getElementById(id).addEventListener("click", (ev) => {
        if (ev.target.id === id) { if (id === "settings-modal") state.formBound = false; ev.currentTarget.classList.add("hidden"); }
      });
    });

    window.addEventListener("keydown", (ev) => {
      if (ev.key === "Escape") {
        if (state.busy) invoke("cancel_agent");
        closeAllPopovers();
        state.formBound = false;
        document.getElementById("settings-modal").classList.add("hidden");
        document.getElementById("themes-modal").classList.add("hidden");
      }
    });

    bindSplitters();
  }

  async function bindEventsFromBackend() {
    if (!listen) return;
    await listen("harness-token", (ev) => {
      const p = getActiveProvider();
      setProviderDot("online", `Подключено: ${p?.name || ""}`);
      state.pendingDelta += ev.payload.text || "";
      if (!state.rafScheduled) { state.rafScheduled = true; requestAnimationFrame(flushDelta); }
    });
    await listen("harness-stats", (ev) => {
      showStats(`${ev.payload.tps.toFixed(1)} ток/с`, `${ev.payload.elapsed_ms} мс`);
    });
    await listen("harness-approval-request", (ev) => {
      if (state.activeRawText) {
        activeSession().items.push({ kind: "msg", role: "assistant", content: state.activeRawText });
        state.activeRawText = ""; state.activeBubbleEl = null;
      }
      const ap = {
        kind: "approval", approval_id: ev.payload.approval_id, tool_id: ev.payload.tool_id,
        name: ev.payload.name, args: ev.payload.args, decided: false, allowed: false, session: false,
      };
      state.approvalCards.set(ap.approval_id, ap);
      activeSession().items.push(ap);
      renderTimeline();
      appendTermLog("agent", "wait", `PERMISSION ? ${ap.name}`, JSON.stringify(ap.args || {}));
    });
    await listen("harness-tool-start", (ev) => {
      if (state.activeRawText) {
        activeSession().items.push({ kind: "msg", role: "assistant", content: state.activeRawText });
        state.activeRawText = ""; state.activeBubbleEl = null;
      }
      const tc = { kind: "tool", id: ev.payload.id, name: ev.payload.name, status: "run", ok: true, output: JSON.stringify(ev.payload.args, null, 2) };
      state.toolCards.set(tc.id, tc);
      activeSession().items.push(tc);
      renderTimeline();
      appendTermLog("agent", "wait", `AGENT ▶ ${ev.payload.name}`, JSON.stringify(ev.payload.args || {}));
    });
    await listen("harness-tool-end", (ev) => {
      const tc = state.toolCards.get(ev.payload.id);
      if (tc) { tc.status = "done"; tc.ok = ev.payload.ok; tc.output = ev.payload.output; tc.elapsed_ms = ev.payload.elapsed_ms; }
      renderTimeline();
      appendTermLog("agent", ev.payload.ok ? "ok" : "err", `AGENT ${ev.payload.ok ? "✓" : "✕"} ${ev.payload.name} · ${ev.payload.elapsed_ms} мс`, (ev.payload.output || "").slice(0, 700));
    });
    await listen("harness-browser-navigate", (ev) => {
      if (ev.payload?.url) {
        document.getElementById("browser-url-input").value = ev.payload.url;
        renderBrowserSnapshot({ url: ev.payload.url, title: ev.payload.url, text: ev.payload.output || "", links: [], status_code: 200, elapsed_ms: 0 });
        setRightTab("browser", true);
      }
    });
    await listen("harness-browser-search", (ev) => {
      if (ev.payload?.query) {
        document.getElementById("browser-url-input").value = ev.payload.query;
        renderBrowserSearchText(ev.payload.query, ev.payload.output || "");
        setRightTab("browser", true);
      }
    });
    await listen("harness-done", () => {
      flushDelta();
      if (state.activeRawText) activeSession().items.push({ kind: "msg", role: "assistant", content: state.activeRawText });
      state.activeRawText = ""; state.activeBubbleEl = null;
      setBusy(false); persistSessions();
    });
    await listen("harness-error", (ev) => {
      flushDelta();
      setProviderDot("offline", "Ошибка подключения к провайдеру");
      activeSession().items.push({ kind: "error", content: ev.payload.message, retryPrompt: state.lastUserPrompt });
      state.activeRawText = ""; state.activeBubbleEl = null;
      setBusy(false); renderTimeline(); persistSessions();
      appendTermLog("agent", "err", "API ✕ ошибка", ev.payload.message);
    });
  }

  async function init() {
    if (!invoke) return;
    state.cfg = await invoke("get_config");
    const shared = await window.RustSuiteThemes.loadShared(invoke);
    applyTheme(shared || "liquid-glass");
    const loaded = await invoke("load_sessions");
    if (Array.isArray(loaded) && loaded.length) {
      state.sessions = loaded;
      state.activeId = loaded[0].id;
    }
    applyPaneSizes();
    bindEvents();
    await bindEventsFromBackend();
    updateHeaderLabels();
    renderSessions();
    renderTimeline();
    refreshFileTree();
    syncSendBtn();
    checkProviderStatus();
    setInterval(async () => {
      const st = await window.RustSuiteThemes.loadShared(invoke);
      if (st && st !== state.theme) applyTheme(st);
    }, 3000);
  }

  document.addEventListener("DOMContentLoaded", init);
})();

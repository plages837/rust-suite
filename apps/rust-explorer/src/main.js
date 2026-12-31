(() => {
  "use strict";

  const invoke = window.__TAURI__?.core?.invoke;

  const SVG = {
    home: '<svg viewBox="0 0 20 20" fill="none"><rect x="3" y="4" width="14" height="10" rx="1.6" stroke="#2dd4bf" stroke-width="1.5"/><path d="M7 16.5h6M10 14v2.5" stroke="#2dd4bf" stroke-width="1.5" stroke-linecap="round"/></svg>',
    folder: '<svg viewBox="0 0 20 20" fill="none"><path d="M2.5 5.5A1.5 1.5 0 0 1 4 4h3.6l1.5 1.8H16a1.5 1.5 0 0 1 1.5 1.5v7.2A1.5 1.5 0 0 1 16 16H4a1.5 1.5 0 0 1-1.5-1.5v-9z" fill="#fbbf24" fill-opacity="0.3" stroke="#fbbf24" stroke-width="1.4"/></svg>',
    desktop: '<svg viewBox="0 0 20 20" fill="none"><rect x="2.5" y="3.5" width="15" height="10.5" rx="1.5" fill="#56ccf2" fill-opacity="0.18" stroke="#56ccf2" stroke-width="1.4"/><path d="M7 16.5h6" stroke="#56ccf2" stroke-width="1.5" stroke-linecap="round"/></svg>',
    downloads: '<svg viewBox="0 0 20 20" fill="none"><path d="M10 3.5v9m0 0l-3.5-3.5M10 12.5l3.5-3.5M4 15.5h12" stroke="#34d399" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    documents: '<svg viewBox="0 0 20 20" fill="none"><path d="M5 3h6.5L15 6.5V16a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z" fill="#60a5fa" fill-opacity="0.18" stroke="#60a5fa" stroke-width="1.4"/><path d="M7 9.5h6M7 12.5h4.5" stroke="#60a5fa" stroke-width="1.3" stroke-linecap="round"/></svg>',
    pictures: '<svg viewBox="0 0 20 20" fill="none"><rect x="3" y="4" width="14" height="12" rx="1.8" fill="#a78bfa" fill-opacity="0.2" stroke="#a78bfa" stroke-width="1.4"/><circle cx="7.2" cy="8" r="1.4" fill="#a78bfa"/><path d="M4 14l4-4 2.8 2.6L13 10.2l3 3.8" stroke="#a78bfa" stroke-width="1.3" stroke-linejoin="round"/></svg>',
    music: '<svg viewBox="0 0 20 20" fill="none"><path d="M8 14V5.5l7-1.5v8.5" stroke="#fbbf24" stroke-width="1.5" stroke-linejoin="round"/><circle cx="6" cy="14.5" r="2" stroke="#fbbf24" stroke-width="1.4"/><circle cx="13" cy="13" r="2" stroke="#fbbf24" stroke-width="1.4"/></svg>',
    videos: '<svg viewBox="0 0 20 20" fill="none"><rect x="2.5" y="4.5" width="15" height="11" rx="1.8" fill="#fb7185" fill-opacity="0.18" stroke="#fb7185" stroke-width="1.4"/><path d="M8.5 7.5l4.5 2.5-4.5 2.5v-5z" fill="#fb7185"/></svg>',
    drive: '<svg viewBox="0 0 24 24" fill="none"><rect x="3" y="6" width="18" height="12" rx="2.2" fill="#56ccf2" fill-opacity="0.15" stroke="#56ccf2" stroke-width="1.6"/><circle cx="17.5" cy="14.5" r="1.2" fill="#34d399"/><path d="M6 14.5h8" stroke="#56ccf2" stroke-width="1.4" stroke-linecap="round"/></svg>',
    file: '<svg viewBox="0 0 20 20" fill="none"><path d="M5 3h6.5L15 6.5V16a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z" stroke="#8e98b0" stroke-width="1.4"/></svg>',
    pin: '<svg viewBox="0 0 20 20" fill="none"><path d="M12.5 3.5l4 4-3 3-.5 4.5-3.5-3.5L5 16l4.5-4.5L6 8l4.5-.5 2-4z" stroke="#fbbf24" stroke-width="1.4" stroke-linejoin="round"/></svg>',
  };

  const CAT_EXTS = {
    img: new Set(["png", "jpg", "jpeg", "webp", "gif", "bmp", "ico", "svg"]),
    code: new Set(["rs", "js", "mjs", "cjs", "ts", "tsx", "jsx", "html", "htm", "css", "json", "toml", "yaml", "yml", "xml", "py", "c", "cpp", "h", "hpp", "cs", "go", "java", "sql", "ps1", "bat", "cmd", "sh"]),
    doc: new Set(["txt", "md", "log", "pdf", "doc", "docx", "xls", "xlsx", "csv", "rtf"]),
    arc: new Set(["zip", "rar", "7z", "tar", "gz", "bz2", "xz"]),
    media: new Set(["mp4", "mkv", "avi", "mov", "webm", "mp3", "wav", "flac", "ogg"]),
    exe: new Set(["exe", "msi", "lnk", "bat", "cmd", "ps1"]),
  };
  const THUMB_EXTS = new Set(["png", "jpg", "jpeg", "webp", "gif", "bmp"]);

  function loadJson(key, fallback) {
    try { return JSON.parse(localStorage.getItem(key) || "null") ?? fallback; }
    catch { return fallback; }
  }
  function saveJson(key, val) {
    try { localStorage.setItem(key, JSON.stringify(val)); } catch {}
  }

  const prefs = Object.assign(
    { theme: "obsidian", accent: "cyan", anim: "subtle", compact: false, sidebarW: 218, previewW: 286 },
    loadJson("re_prefs", {})
  );

  const DEFAULT_TAGS = [
    { id: "work", name: "Работа", color: "#60a5fa", items: [] },
    { id: "important", name: "Важное", color: "#fb7185", items: [] },
    { id: "projects", name: "Проекты", color: "#a78bfa", items: [] },
    { id: "media", name: "Медиа", color: "#fbbf24", items: [] },
    { id: "personal", name: "Личное", color: "#34d399", items: [] },
  ];

  function loadTags() {
    const saved = loadJson("re_tags", null);
    return Array.isArray(saved) && saved.length ? saved : DEFAULT_TAGS;
  }

  let tabCounter = 1;
  const state = {
    tabs: [{ id: 1, path: "HOME", title: "Этот компьютер", history: ["HOME"], histIdx: 0 }],
    activeTabId: 1,
    closedTabs: [],
    activePane: "left",
    dualPane: false,
    rightPath: "HOME",
    rightEntries: [],
    sidebar: { known_folders: [], drives: [] },
    pinned: loadJson("re_pinned", []),
    tags: loadTags(),
    tagAssignPaths: [],
    newTagColor: "#56ccf2",
    justDragged: false,
    galleryEntries: [],
    dirEntries: [],
    entries: [],
    selected: new Set(),
    lastSelectedIdx: -1,
    clipboard: { paths: [], cut: false },
    undoStack: [],
    viewMode: "details",
    sort: { key: "name", dir: "asc" },
    categoryFilter: "all",
    showHidden: false,
    showPreview: true,
    deepSearch: false,
    skipJunk: true,
    inSearchMode: false,
    isSearching: false,
    searchMeta: { scanned: 0, truncated: false, cancelled: false },
    searchSeq: 0,
    searchQuery: "",
    searchHistory: loadJson("re_search_hist", []),
    iconCache: new Map(),
    thumbCache: new Map(),
    thumbRequested: new Set(),
    thumbFetchBusy: false,
    promptCb: null,
    propsPath: null,
    ctxPath: null,
    ctxTabId: null,
    toastTimer: null,
    qlText: "",
    qlPath: "",
    paletteIdx: 0,
    paletteItems: [],
    fileDrag: null,
    tabDrag: null,
  };

  function esc(v) {
    return String(v ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function fmtSize(bytes) {
    if (bytes >= 1024 ** 3) return `${(bytes / 1024 ** 3).toFixed(2)} ГБ`;
    if (bytes >= 1024 ** 2) return `${(bytes / 1024 ** 2).toFixed(1)} МБ`;
    if (bytes >= 1024) return `${(bytes / 1024).toFixed(0)} КБ`;
    return `${bytes} Б`;
  }

  function fmtDate(unixSecs) {
    if (!unixSecs) return "—";
    try {
      return new Date(unixSecs * 1000).toLocaleString("ru-RU", {
        day: "2-digit", month: "2-digit", year: "numeric",
        hour: "2-digit", minute: "2-digit",
      });
    } catch { return "—"; }
  }

  function fileCategory(entry) {
    if (entry.is_dir) return "dir";
    const ext = (entry.ext || "").toLowerCase();
    for (const [cat, set] of Object.entries(CAT_EXTS)) {
      if (set.has(ext)) return cat;
    }
    return "other";
  }

  function activeTab() {
    return state.tabs.find((t) => t.id === state.activeTabId) || state.tabs[0];
  }

  function tabTitleForPath(p) {
    if (!p || p === "HOME") return "Этот компьютер";
    if (p === "GALLERY") return "Галерея";
    if (p.startsWith("TAG:")) {
      const t = state.tags.find((x) => x.id === p.slice(4));
      return t ? `Тэг: ${t.name}` : "Тэг";
    }
    const cleaned = p.replace(/[\\/]+$/, "");
    if (!cleaned) return p;
    const parts = cleaned.split(/[\\/]/);
    return parts[parts.length - 1] || p;
  }

  function saveTags() { saveJson("re_tags", state.tags); }
  function getTagsForPath(path) {
    const low = String(path || "").toLowerCase();
    return state.tags.filter((t) => (t.items || []).some((it) => it.path.toLowerCase() === low)).map((t) => t.id);
  }
  function toggleTagForPath(path, tagId, isDir = false) {
    const t = state.tags.find((x) => x.id === tagId);
    if (!t) return;
    t.items = t.items || [];
    const low = path.toLowerCase();
    const idx = t.items.findIndex((x) => x.path.toLowerCase() === low);
    if (idx >= 0) t.items.splice(idx, 1);
    else t.items.push({ path, is_dir: Boolean(isDir), name: tabTitleForPath(path) });
    saveTags();
    renderSidebar();
    if (activeTab().path === `TAG:${tagId}`) renderTagView(tagId);
  }
  function addPathsToTag(paths, tagId) {
    const t = state.tags.find((x) => x.id === tagId);
    if (!t) return;
    t.items = t.items || [];
    let added = 0;
    for (const p of paths) {
      const low = p.toLowerCase();
      if (t.items.some((x) => x.path.toLowerCase() === low)) continue;
      const e = state.entries.find((x) => x.path.toLowerCase() === low);
      t.items.push({ path: p, is_dir: Boolean(e?.is_dir), name: tabTitleForPath(p) });
      added++;
    }
    saveTags();
    renderSidebar();
    toast(added ? `Добавлено в тэг «${t.name}»: ${added}` : `Уже в тэге «${t.name}»`, "ok");
    if (activeTab().path === `TAG:${tagId}`) renderTagView(tagId);
  }
  function inlineTagDots(path) {
    const ids = getTagsForPath(path);
    if (!ids.length) return "";
    return `<span class="inline-tags">${ids.map((id) => {
      const t = state.tags.find((x) => x.id === id);
      return t ? `<span class="tag-dot" style="background:${t.color}" title="${esc(t.name)}"></span>` : "";
    }).join("")}</span>`;
  }
  function openTagAssignModal(paths) {
    state.tagAssignPaths = paths.slice();
    const listEl = document.getElementById("tag-assign-list");
    const first = paths[0] || "";
    const cur = new Set(getTagsForPath(first));
    listEl.innerHTML = state.tags.map((t) => {
      const on = cur.has(t.id);
      return `<button type="button" class="insp-tag-pill ${on ? "active" : ""}" style="--tc:${t.color}" data-assign-tid="${esc(t.id)}"><span class="tag-dot" style="background:${t.color}"></span>${esc(t.name)}</button>`;
    }).join("");
    document.getElementById("tag-assign-modal").classList.remove("hidden", "closing");
  }
  function openItemSmart(path, isDir) {
    if (isDir) { navigate(path, true); return; }
    const low = path.toLowerCase();
    if (low.endsWith(".zip") || low.endsWith(".tar") || low.endsWith(".tar.gz") || low.endsWith(".tgz")) { window.REArchiver.openArchive(path); return; }
    if (window.REMedia.isPhotoPath(path)) {
      const photos = getVisibleEntries().filter((e) => !e.is_dir && window.REMedia.isPhotoPath(e.path)).map((e) => e.path);
      window.REMedia.openPhoto(path, photos.length ? photos : [path]);
      return;
    }
    if (window.REMedia.isVideoPath(path)) {
      const vids = getVisibleEntries().filter((e) => !e.is_dir && window.REMedia.isVideoPath(e.path)).map((e) => e.path);
      window.REMedia.openVideo(path, vids.length ? vids : [path]);
      return;
    }
    invoke("open_item", { path }).catch((e) => toast(`${e}`, "err"));
  }

  function saveTabs() {
    saveJson("re_tabs", state.tabs.map((t) => ({ path: t.path })));
  }

  function applyPrefs(broadcast = false) {
    document.body.classList.remove("theme-obsidian", "theme-slate", "theme-oled", "accent-cyan", "accent-indigo", "accent-emerald", "accent-rose", "accent-amber", "anim-subtle", "anim-vivid", "anim-off", "compact");
    document.body.classList.add(`accent-${prefs.accent || "cyan"}`, `anim-${prefs.anim}`);
    if (window.RustSuiteThemes) {
      const t = window.RustSuiteThemes.apply(prefs.theme);
      prefs.theme = t.id;
      if (broadcast && invoke) window.RustSuiteThemes.saveShared(invoke, t.id);
    } else {
      document.body.classList.add(`theme-${prefs.theme}`);
    }
    if (prefs.compact) document.body.classList.add("compact");
    document.getElementById("sidebar").style.width = `${Math.max(150, Math.min(340, prefs.sidebarW))}px`;
    document.getElementById("preview-pane").style.width = `${Math.max(190, Math.min(480, prefs.previewW))}px`;
    document.querySelectorAll("#prefs-menu [data-theme]").forEach((b) => b.classList.toggle("active", b.dataset.theme === prefs.theme));
    document.querySelectorAll("#prefs-menu [data-anim]").forEach((b) => b.classList.toggle("active", b.dataset.anim === prefs.anim));
    document.querySelectorAll("#prefs-menu [data-accent]").forEach((b) => b.classList.toggle("active", b.dataset.accent === (prefs.accent || "cyan")));
    document.querySelector('#prefs-menu [data-pref="compact"]')?.classList.toggle("active", prefs.compact);
    saveJson("re_prefs", prefs);
  }

  function openThemesModal() {
    window.RustSuiteThemes?.renderGallery(document.getElementById("re-theme-gallery"), prefs.theme, (id) => {
      prefs.theme = id;
      applyPrefs(true);
    });
    document.getElementById("themes-modal")?.classList.remove("hidden", "closing");
  }

  function syncPreviewVisibility() {
    const t = activeTab();
    const wideView = t.path === "HOME" || t.path === "GALLERY" || t.path.startsWith("TAG:") || state.viewMode === "gallery";
    const collapse = !state.showPreview || (wideView && !state.dualPane && !state.inSearchMode);
    const pane = document.getElementById("preview-pane");
    const split = document.getElementById("preview-splitter");
    pane.classList.toggle("collapsed", collapse);
    split.classList.toggle("hidden", collapse);
    if (!collapse) pane.style.width = `${Math.max(190, Math.min(480, prefs.previewW))}px`;
    document.getElementById("btn-preview").classList.toggle("active", state.showPreview);
  }

  function setSearching(on) {
    state.isSearching = on;
    document.getElementById("search-spinner")?.classList.toggle("hidden", !on);
    document.getElementById("search-icon")?.classList.toggle("hidden", on);
    document.getElementById("nav-loader")?.classList.toggle("hidden", !on);
  }

  function saveSearchHistory(q) {
    const clean = q.trim();
    if (!clean) return;
    state.searchHistory = [clean, ...state.searchHistory.filter((x) => x.toLowerCase() !== clean.toLowerCase())].slice(0, 8);
    saveJson("re_search_hist", state.searchHistory);
  }

  function highlightMatch(name, query) {
    const safe = esc(name);
    const q = (query || "").trim();
    if (!q) return safe;
    const words = q.split(/\s+/).filter((w) => !w.includes(":") && w.replace(/[*?]/g, "").length >= 2);
    if (!words.length) return safe;
    const cleaned = words.map((w) => w.replace(/[*?]/g, "").replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
    try {
      const re = new RegExp(`(${cleaned.join("|")})`, "ig");
      return safe.replace(re, '<mark class="search-hl">$1</mark>');
    } catch { return safe; }
  }

  function wildcardMatchJs(pattern, text) {
    const escaped = pattern.replace(/[.+^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*").replace(/\?/g, ".");
    try { return new RegExp(`^${escaped}$`, "i").test(text); } catch { return false; }
  }

  function parseSizeJs(raw) {
    const m = String(raw || "").trim().toLowerCase().match(/^([<>]=?)(\d+(?:\.\d+)?)(b|k|kb|m|mb|g|gb)?$/);
    if (!m) return null;
    const op = m[1].startsWith(">") ? ">" : "<";
    const num = parseFloat(m[2]);
    const mult = m[3]?.startsWith("g") ? 1024 ** 3 : m[3]?.startsWith("m") ? 1024 ** 2 : m[3]?.startsWith("k") ? 1024 : 1;
    return { op, bytes: num * mult };
  }

  function matchesSmartFilter(entry, query) {
    const tokens = query.trim().split(/\s+/).filter(Boolean);
    const nm = entry.name.toLowerCase();
    const ext = (entry.ext || "").toLowerCase();
    for (const raw of tokens) {
      const low = raw.toLowerCase();
      if (low.startsWith("ext:")) {
        const list = low.slice(4).split(",").map((x) => x.trim().replace(/^\./, "")).filter(Boolean);
        if (entry.is_dir || !list.includes(ext)) return false;
      } else if (low.startsWith("size:")) {
        const sz = parseSizeJs(low.slice(5));
        if (sz) {
          if (entry.is_dir) return false;
          if (sz.op === ">" && entry.size_bytes < sz.bytes) return false;
          if (sz.op === "<" && entry.size_bytes > sz.bytes) return false;
        }
      } else if (low.includes("*") || low.includes("?")) {
        if (!wildcardMatchJs(low, nm)) return false;
      } else if (!nm.includes(low)) {
        return false;
      }
    }
    return true;
  }

  function parentOfPath(p) {
    const c = String(p || "").replace(/[\\/]+$/, "");
    const idx = Math.max(c.lastIndexOf("\\"), c.lastIndexOf("/"));
    return idx > 2 ? c.slice(0, idx) : c;
  }

  function toast(msg, kind = "ok", ms = 3200) {
    const el = document.getElementById("toast");
    el.textContent = msg;
    el.className = `toast ${kind}`;
    if (state.toastTimer) clearTimeout(state.toastTimer);
    state.toastTimer = setTimeout(() => el.classList.add("hidden"), ms);
  }

  function copyStr(text, label = "Скопировано") {
    navigator.clipboard.writeText(text).then(() => toast(label, "ok")).catch(() => toast("Не удалось скопировать", "err"));
  }

  function iconKeyFor(entry, large) {
    const lowerExt = (entry.ext || "").toLowerCase();
    const real = !entry.is_dir && ["exe", "lnk", "ico", "scr"].includes(lowerExt);
    if (real) return `${large ? "L" : "S"}:file:${entry.path.toLowerCase()}`;
    if (entry.is_dir) return `${large ? "L" : "S"}:dir`;
    return `${large ? "L" : "S"}:ext:${lowerExt || "none"}`;
  }

  function renderIconHtml(entry, large = false) {
    const key = iconKeyFor(entry, large);
    const cached = state.iconCache.get(key);
    const cls = large ? "grid-thumb" : "file-icon";
    if (cached) return `<img class="${cls}" data-icon-key="${esc(key)}" src="${cached}" alt="" draggable="false" />`;
    return entry.is_dir
      ? `<span class="${cls}" data-icon-key="${esc(key)}" style="display:inline-flex">${SVG.folder}</span>`
      : `<span class="${cls}" data-icon-key="${esc(key)}" style="display:inline-flex">${SVG.file}</span>`;
  }

  function applyLoadedIcons(updatedKeys) {
    if (!updatedKeys.length) return;
    const keySet = new Set(updatedKeys);
    document.querySelectorAll("[data-icon-key]").forEach((el) => {
      const key = el.dataset.iconKey;
      if (!keySet.has(key) || el.tagName === "IMG") return;
      const url = state.iconCache.get(key);
      if (!url) return;
      const img = document.createElement("img");
      img.className = el.className;
      img.dataset.iconKey = key;
      img.src = url;
      img.alt = "";
      img.draggable = false;
      el.replaceWith(img);
    });
  }

  async function fetchMissingIcons(entries) {
    const large = state.viewMode !== "details";
    const reqs = [];
    const seen = new Set();
    for (const e of entries) {
      const key = iconKeyFor(e, large);
      if (state.iconCache.has(key) || seen.has(key)) continue;
      seen.add(key);
      reqs.push({ key, path: e.path, is_dir: e.is_dir, ext: e.ext || "", large });
      if (reqs.length >= 100) break;
    }
    if (!reqs.length) return;
    try {
      const map = await invoke("get_icons", { requests: reqs });
      const updated = [];
      for (const [k, v] of Object.entries(map || {})) {
        if (v) { state.iconCache.set(k, v); updated.push(k); }
      }
      applyLoadedIcons(updated);
    } catch {}
  }

  function isThumbEligible(entry) {
    return !entry.is_dir && THUMB_EXTS.has((entry.ext || "").toLowerCase()) && entry.size_bytes > 0 && entry.size_bytes <= 3 * 1024 * 1024;
  }

  function renderGridMediaHtml(entry) {
    const thumb = isThumbEligible(entry) ? state.thumbCache.get(entry.path) : null;
    if (thumb) {
      return `<div class="grid-thumb-wrap" data-thumb-path="${esc(entry.path)}"><img class="grid-thumb-img" src="${thumb}" alt="" draggable="false" decoding="async" /></div>`;
    }
    const attr = isThumbEligible(entry) ? ` data-thumb-path="${esc(entry.path)}"` : "";
    return `<div class="grid-thumb-wrap"${attr}>${renderIconHtml(entry, true)}</div>`;
  }

  function applyLoadedThumbnails(updatedPaths) {
    if (!updatedPaths.length) return;
    const set = new Set(updatedPaths);
    document.querySelectorAll("[data-thumb-path]").forEach((wrap) => {
      const p = wrap.dataset.thumbPath;
      if (!set.has(p)) return;
      const url = state.thumbCache.get(p);
      if (!url || wrap.querySelector(".grid-thumb-img")) return;
      const img = document.createElement("img");
      img.className = "grid-thumb-img";
      img.src = url;
      img.alt = "";
      img.draggable = false;
      img.decoding = "async";
      wrap.innerHTML = "";
      wrap.appendChild(img);
    });
  }

  async function fetchThumbnails(entries) {
    if (state.viewMode === "details" || state.thumbFetchBusy || !Array.isArray(entries)) return;
    const batch = [];
    for (const e of entries) {
      if (!isThumbEligible(e)) continue;
      if (state.thumbCache.has(e.path) || state.thumbRequested.has(e.path)) continue;
      batch.push(e.path);
      if (batch.length >= 24) break;
    }
    if (!batch.length) return;
    state.thumbFetchBusy = true;
    batch.forEach((p) => state.thumbRequested.add(p));
    try {
      const map = await invoke("get_thumbnails", { paths: batch });
      const updated = [];
      for (const [p, url] of Object.entries(map || {})) {
        if (url) { state.thumbCache.set(p, url); updated.push(p); }
      }
      for (const p of batch) {
        if (!state.thumbCache.has(p)) state.thumbCache.set(p, null);
      }
      applyLoadedThumbnails(updated);
    } catch {} finally {
      state.thumbFetchBusy = false;
      const remaining = entries.some((e) => isThumbEligible(e) && !state.thumbCache.has(e.path) && !state.thumbRequested.has(e.path));
      if (remaining && state.viewMode !== "details") {
        setTimeout(() => fetchThumbnails(getVisibleEntries()), 60);
      }
    }
  }

  function updateSelectionDock() {
    const dock = document.getElementById("selection-dock");
    if (!dock) return;
    const count = state.selected.size;
    const inDir = activeTab().path !== "HOME";
    if (!inDir || count === 0) {
      if (!dock.classList.contains("hidden") && !dock.classList.contains("closing")) {
        dock.classList.add("closing");
        setTimeout(() => {
          if (state.selected.size === 0 || activeTab().path === "HOME") {
            dock.classList.add("hidden");
            dock.classList.remove("closing");
          }
        }, 160);
      }
      return;
    }
    dock.classList.remove("hidden", "closing");
    document.getElementById("dock-count").textContent = String(count);
    const single = count === 1;
    dock.querySelector('[data-dock="open"]').disabled = !single;
    dock.querySelector('[data-dock="quicklook"]').disabled = !single;
    dock.querySelector('[data-dock="rename"]').disabled = false;
    dock.querySelector('[data-dock="props"]').disabled = !single;
    const cmpBtn = dock.querySelector('[data-dock="compare"]');
    if (cmpBtn) cmpBtn.disabled = count !== 2;
  }

  function syncSelectionClasses() {
    const cutSet = new Set(state.clipboard.cut ? state.clipboard.paths : []);
    document.querySelectorAll("#view-container [data-path]").forEach((el) => {
      const p = el.dataset.path;
      el.classList.toggle("selected", state.selected.has(p));
      el.classList.toggle("cut", cutSet.has(p));
    });
    const list = getVisibleEntries();
    const selSize = list
      .filter((e) => state.selected.has(e.path) && !e.is_dir)
      .reduce((sum, e) => sum + (e.size_bytes || 0), 0);
    const selLabel = state.selected.size
      ? `  ·  Выбрано: ${state.selected.size}${selSize ? ` (${fmtSize(selSize)})` : ""}`
      : "";
    document.getElementById("status-left").textContent = `Элементов: ${list.length}${selLabel}`;
    updateToolbar();
    updateSelectionDock();
  }

  async function refreshSidebarData() {
    try {
      state.sidebar = await invoke("get_sidebar_data");
      renderSidebar();
      if (activeTab().path === "HOME") renderHomeView();
    } catch {}
  }

  function updateSidebarPill() {
    const pill = document.getElementById("sidebar-pill");
    const active = document.querySelector(".side-item.active");
    if (!pill || !active) return;
    pill.style.opacity = "1";
    pill.style.height = `${Math.max(14, active.offsetHeight - 14)}px`;
    pill.style.transform = `translateY(${active.offsetTop + 7}px)`;
  }

  function renderSidebar() {
    const tab = activeTab();
    const knownEl = document.getElementById("side-known");
    const homeBtn = `<button class="side-item ${tab.path === "HOME" ? "active" : ""}" type="button" data-nav="HOME">${SVG.home}<span>Этот компьютер</span></button>`;
    knownEl.innerHTML = homeBtn + state.sidebar.known_folders
      .map((f) => {
        const ico = SVG[f.id] || SVG.folder;
        const isAct = tab.path.toLowerCase() === f.path.toLowerCase();
        return `<button class="side-item ${isAct ? "active" : ""}" type="button" data-nav="${esc(f.path)}">${ico}<span>${esc(f.name)}</span></button>`;
      })
      .join("");

    const pinWrap = document.getElementById("side-pinned-wrap");
    const pinEl = document.getElementById("side-pinned");
    if (state.pinned.length) {
      pinWrap.classList.remove("hidden");
      pinEl.innerHTML = state.pinned
        .map((p) => {
          const isAct = tab.path.toLowerCase() === p.toLowerCase();
          return `<button class="side-item ${isAct ? "active" : ""}" type="button" data-nav="${esc(p)}" title="${esc(p)}">
            ${SVG.pin}<span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(tabTitleForPath(p))}</span>
            <span class="side-unpin" data-unpin="${esc(p)}" title="Открепить">×</span>
          </button>`;
        })
        .join("");
    } else {
      pinWrap.classList.add("hidden");
    }

    const drivesEl = document.getElementById("side-drives");
    drivesEl.innerHTML = state.sidebar.drives
      .map((d) => {
        const isAct = tab.path.toLowerCase() === d.path.toLowerCase();
        return `<button class="side-item ${isAct ? "active" : ""}" type="button" data-nav="${esc(d.path)}">
          ${SVG.drive}
          <div class="side-drive-meta">
            <span>${esc(d.label || d.drive_type)} (${esc(d.path.replace(/\\$/, ""))})</span>
            <div class="mini-bar"><div class="mini-bar-fill" style="width:${d.percent.toFixed(0)}%"></div></div>
          </div>
        </button>`;
      })
      .join("");

    document.getElementById("side-gallery-btn")?.classList.toggle("active", tab.path === "GALLERY");
    const tagsEl = document.getElementById("side-tags");
    if (tagsEl) {
      tagsEl.innerHTML = state.tags
        .map((t) => {
          const isAct = tab.path === `TAG:${t.id}`;
          return `<button class="side-item ${isAct ? "active" : ""}" type="button" data-nav="TAG:${esc(t.id)}" data-tag-drop="${esc(t.id)}">
            <span class="tag-dot" style="background:${t.color}"></span>
            <span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(t.name)}</span>
            <span class="tag-count">${(t.items || []).length}</span>
          </button>`;
        })
        .join("");
    }

    requestAnimationFrame(updateSidebarPill);
  }

  function renderTabs() {
    const bar = document.getElementById("tabs-bar");
    bar.innerHTML = state.tabs
      .map((t) => {
        const active = t.id === state.activeTabId ? "active" : "";
        return `<div class="tab-item ${active}" data-tid="${t.id}" title="${esc(t.path === "HOME" ? "Этот компьютер" : t.path)}">
          <span class="tab-label">${esc(t.title)}</span>
          ${state.tabs.length > 1 ? `<button class="tab-close" type="button" data-close-tid="${t.id}">×</button>` : ""}
        </div>`;
      })
      .join("");
  }

  function renderBreadcrumbs(path) {
    const bc = document.getElementById("breadcrumbs");
    if (path === "HOME") {
      bc.innerHTML = `<button class="crumb current" type="button" data-nav="HOME">Этот компьютер</button>`;
      return;
    }
    if (path === "GALLERY") {
      bc.innerHTML = `<button class="crumb" type="button" data-nav="HOME">Компьютер</button><span class="crumb-sep">›</span><button class="crumb current" type="button" data-nav="GALLERY">Галерея</button>`;
      return;
    }
    if (path.startsWith("TAG:")) {
      const t = state.tags.find((x) => x.id === path.slice(4));
      bc.innerHTML = `<button class="crumb" type="button" data-nav="HOME">Компьютер</button><span class="crumb-sep">›</span><button class="crumb current" type="button">${esc(t ? `Тэг: ${t.name}` : "Тэг")}</button>`;
      return;
    }
    const parts = path.split(/[\\/]/).filter(Boolean);
    let acc = "";
    const crumbs = [`<button class="crumb" type="button" data-nav="HOME">Компьютер</button>`];
    parts.forEach((part, idx) => {
      acc = idx === 0 ? `${part}\\` : `${acc.replace(/\\$/, "")}\\${part}`;
      const isLast = idx === parts.length - 1;
      crumbs.push('<span class="crumb-sep">›</span>');
      crumbs.push(`<button class="crumb ${isLast ? "current" : ""}" type="button" data-nav="${esc(acc)}">${esc(part)}</button>`);
    });
    bc.innerHTML = crumbs.join("");
  }

  function updateToolbar() {
    const tab = activeTab();
    const isVirtual = tab.path === "HOME" || tab.path === "GALLERY" || tab.path.startsWith("TAG:");
    const inDir = !isVirtual;
    const selCount = state.selected.size;
    document.getElementById("btn-back").disabled = tab.histIdx <= 0;
    document.getElementById("btn-fwd").disabled = tab.histIdx >= tab.history.length - 1;
    document.getElementById("btn-up").disabled = !inDir;
    document.getElementById("btn-create").disabled = !inDir;
    document.getElementById("btn-cut").disabled = selCount === 0;
    document.getElementById("btn-copy").disabled = selCount === 0;
    document.getElementById("btn-paste").disabled = !inDir || state.clipboard.paths.length === 0;
    document.getElementById("btn-rename").disabled = selCount === 0;
    document.getElementById("btn-delete").disabled = selCount === 0;
    document.getElementById("btn-props").disabled = selCount !== 1;
    document.getElementById("btn-zip").disabled = selCount === 0;
    document.getElementById("btn-open-with").disabled = selCount !== 1;
    document.getElementById("btn-terminal").disabled = !inDir;
    document.getElementById("btn-undo").disabled = state.undoStack.length === 0;
    document.getElementById("btn-dual").classList.toggle("active", state.dualPane);
    document.getElementById("filter-strip").classList.toggle("hidden", !inDir);
    document.getElementById("pane-left-label").textContent = inDir ? tab.path : tabTitleForPath(tab.path);
  }

  function buildHomeMarkup(drives, folders, compact = false) {
    const quick = folders
      .map(
        (f, i) => `<div class="quick-card" data-cat="${esc(f.id)}" style="--i:${i}" data-open-dir="${esc(f.path)}">
          <div class="quick-ico-pill">${SVG[f.id] || SVG.folder}</div>
          <div class="quick-meta">
            <strong>${esc(f.name)}</strong>
            <span>${esc(f.path)}</span>
          </div>
        </div>`
      )
      .join("");

    const sumTotal = drives.reduce((s, d) => s + (d.total_bytes || 0), 0);
    const sumFree = drives.reduce((s, d) => s + (d.free_bytes || 0), 0);
    const sumUsed = Math.max(0, sumTotal - sumFree);
    const sumPct = sumTotal > 0 ? (sumUsed / sumTotal) * 100 : 0;
    const segColors = ["#56ccf2", "#a78bfa", "#34d399", "#fbbf24"];

    const summaryHtml = !compact && sumTotal > 0
      ? `<div class="storage-summary">
          <div class="storage-sum-head">
            <span class="storage-sum-title">Сводка хранилища</span>
            <span class="storage-sum-stats">Занято <strong>${fmtSize(sumUsed)}</strong> (${sumPct.toFixed(0)}%) · Свободно ${fmtSize(sumFree)} из ${fmtSize(sumTotal)}</span>
          </div>
          <div class="storage-sum-bar">
            ${drives
              .map((d, idx) => {
                const used = Math.max(0, (d.total_bytes || 0) - (d.free_bytes || 0));
                const share = (used / sumTotal) * 100;
                return `<div class="storage-sum-seg seg-${idx % 4}" style="width:${Math.max(share, 0.8).toFixed(2)}%" title="${esc(d.path)} — ${fmtSize(used)} занято"></div>`;
              })
              .join("")}
          </div>
          <div class="storage-legend">
            ${drives
              .map((d, idx) => {
                const used = Math.max(0, (d.total_bytes || 0) - (d.free_bytes || 0));
                return `<span class="legend-item"><span class="legend-dot" style="background:${segColors[idx % 4]}"></span>${esc(d.path.replace(/\\$/, ""))} · ${fmtSize(used)}</span>`;
              })
              .join("")}
          </div>
        </div>`
      : "";

    const drivesHtml = drives
      .map(
        (d, i) => `<div class="drive-card" style="--i:${i}" data-open-dir="${esc(d.path)}">
          <div class="drive-head">
            ${SVG.drive}
            <div>
              <div class="drive-name">${esc(d.label || d.drive_type)} (${esc(d.path.replace(/\\$/, ""))})</div>
              <div class="drive-sub">${esc(d.fs_type || d.drive_type)} · ${esc(d.drive_type)}</div>
            </div>
          </div>
          <div class="drive-bar"><div class="drive-fill ${d.percent >= 90 ? "warn" : i % 3 === 1 ? "seg-1" : i % 3 === 2 ? "seg-2" : ""}" style="width:${d.percent.toFixed(1)}%"></div></div>
          <div class="drive-foot"><span>${fmtSize(d.free_bytes)} свободно</span><span>из ${fmtSize(d.total_bytes)}</span></div>
        </div>`
      )
      .join("");

    return `<div class="home-canvas">
      <div class="home-title">Быстрый доступ <span class="home-title-count">${folders.length}</span></div>
      <div class="home-quick-grid">${quick}</div>
      ${summaryHtml}
      <div class="home-title">Устройства и диски <span class="home-title-count">${drives.length}</span></div>
      <div class="drives-grid">${drivesHtml}</div>
    </div>`;
  }

  function renderHomeView() {
    const container = document.getElementById("view-container");
    const allDrives = state.sidebar.drives || [];
    container.innerHTML = buildHomeMarkup(allDrives, state.sidebar.known_folders || [], false);
    const sumTotal = allDrives.reduce((s, d) => s + (d.total_bytes || 0), 0);
    const sumFree = allDrives.reduce((s, d) => s + (d.free_bytes || 0), 0);
    document.getElementById("status-left").textContent = `Дисков: ${allDrives.length}`;
    document.getElementById("status-right").textContent = sumTotal ? `Всего: ${fmtSize(sumTotal)} · Свободно: ${fmtSize(sumFree)}` : "";
    updateSelectionDock();
    syncPreviewVisibility();
  }

  function sortEntries(list) {
    const { key, dir } = state.sort;
    const mult = dir === "asc" ? 1 : -1;
    return list.slice().sort((a, b) => {
      if (a.is_dir !== b.is_dir) return a.is_dir ? -1 : 1;
      if (key === "name") return a.name.localeCompare(b.name, "ru", { sensitivity: "base", numeric: true }) * mult;
      if (key === "type_label") {
        const c = (a.type_label || "").localeCompare(b.type_label || "", "ru", { sensitivity: "base" });
        return c !== 0 ? c * mult : a.name.localeCompare(b.name, "ru", { sensitivity: "base" });
      }
      const d = (a[key] || 0) - (b[key] || 0);
      return d !== 0 ? d * mult : a.name.localeCompare(b.name, "ru", { sensitivity: "base" });
    });
  }

  function getVisibleEntries() {
    const q = state.searchQuery.trim();
    let filtered = state.inSearchMode
      ? state.entries
      : (q ? state.entries.filter((e) => matchesSmartFilter(e, q)) : state.entries);
    if (state.categoryFilter !== "all") {
      filtered = filtered.filter((e) => fileCategory(e) === state.categoryFilter);
    }
    return sortEntries(filtered);
  }

  function sortHeaderHtml(key, label, widthStyle, extraCls = "") {
    const isSorted = state.sort.key === key;
    const cls = ["sortable", extraCls, isSorted ? (state.sort.dir === "asc" ? "sorted-asc" : "sorted-desc") : ""]
      .filter(Boolean).join(" ");
    const ind = isSorted ? (state.sort.dir === "asc" ? "▲" : "▼") : "";
    return `<th class="${cls}" data-sort="${key}" style="${widthStyle}">${label}<span class="sort-indicator">${ind}</span></th>`;
  }

  function renderEntries() {
    const tab = activeTab();
    if (tab.path === "HOME" && !state.inSearchMode) { renderHomeView(); return; }
    if (tab.path === "GALLERY" && !state.inSearchMode) {
      window.REMedia.renderGalleryView(document.getElementById("view-container"), state.galleryEntries, "Галерея (Изображения и Загрузки)");
      return;
    }
    if (tab.path.startsWith("TAG:") && !state.inSearchMode) { renderTagView(tab.path.slice(4)); return; }
    syncPreviewVisibility();
    const container = document.getElementById("view-container");
    const list = getVisibleEntries();
    if (state.viewMode === "gallery" && !state.inSearchMode) {
      window.REMedia.renderGalleryView(container, list, tab.title);
      return;
    }

    const q = state.searchQuery.trim();
    let bannerHtml = "";
    if (state.inSearchMode) {
      bannerHtml = `<div class="search-banner">
        <div class="search-banner-left">
          <strong>Поиск: «${esc(q)}»</strong>
          <span class="meta-badge">${list.length} найдено</span>
          <span class="muted">Проверено папок: ${state.searchMeta.scanned}${state.searchMeta.truncated ? " (лимит)" : ""}${state.searchMeta.cancelled ? " · остановлено" : ""}</span>
        </div>
        <div style="display:flex;gap:6px">
          ${state.isSearching ? '<button type="button" class="cmd-btn danger" id="btn-stop-search">Стоп</button>' : ""}
          <button type="button" class="cmd-btn" id="btn-clear-search-banner">Очистить поиск</button>
        </div>
      </div>`;
    } else if (q && tab.path !== "HOME") {
      bannerHtml = `<div class="search-banner">
        <div class="search-banner-left">
          <span>Фильтр в папке: <strong>«${esc(q)}»</strong> (${list.length})</span>
        </div>
        <button type="button" class="cmd-btn accent" id="btn-deep-now">Искать глубже в подпапках (Enter)</button>
      </div>`;
    }

    if (!list.length) {
      container.innerHTML = `${bannerHtml}<div class="empty-state">
        <div style="margin-bottom:10px">${state.isSearching ? "Идёт поиск по файлам..." : "Ничего не найдено"}</div>
        ${!state.isSearching && (q || state.categoryFilter !== "all") ? '<button type="button" class="cmd-btn accent" id="btn-reset-filters">Сбросить фильтры и поиск</button>' : ""}
      </div>`;
      document.getElementById("status-left").textContent = "0 элементов";
      bindBannerButtons();
      updateSelectionDock();
      return;
    }

    const cutSet = new Set(state.clipboard.cut ? state.clipboard.paths : []);
    if (state.viewMode === "details" || state.inSearchMode) {
      container.innerHTML = `${bannerHtml}<table class="file-table">
        <thead><tr>
          ${sortHeaderHtml("name", "Имя", "width:auto")}
          ${sortHeaderHtml("modified_unix", "Дата изменения", "width:150px")}
          ${sortHeaderHtml("type_label", "Тип", "width:170px")}
          ${sortHeaderHtml("size_bytes", "Размер", "width:100px", "num")}
          ${state.inSearchMode ? '<th style="width:94px"></th>' : ""}
        </tr></thead>
        <tbody>${list
          .map((e, i) => {
            const sel = state.selected.has(e.path) ? "selected" : "";
            const cut = cutSet.has(e.path) ? "cut" : "";
            const hid = e.is_hidden || e.is_system ? "hidden-item" : "";
            const cat = fileCategory(e);
            const nameHtml = highlightMatch(e.name, q);
            const subPath = state.inSearchMode ? `<div class="result-parent-path" title="${esc(parentOfPath(e.path))}">${esc(parentOfPath(e.path))}</div>` : "";
            return `<tr class="file-row ${sel} ${cut} ${hid}" style="--i:${i}" data-path="${esc(e.path)}" data-dir="${e.is_dir}" data-name="${esc(e.name)}">
              <td><div class="name-cell">${renderIconHtml(e, false)}<div style="min-width:0;overflow:hidden"><div style="display:flex;align-items:center"><span class="file-name-text" title="${esc(e.path)}">${nameHtml}</span>${inlineTagDots(e.path)}</div>${subPath}</div></div></td>
              <td class="muted">${fmtDate(e.modified_unix)}</td>
              <td><span class="type-pill"><span class="type-dot cat-${cat}"></span>${esc(e.type_label)}</span></td>
              <td class="num muted">${e.is_dir ? "" : fmtSize(e.size_bytes)}</td>
              ${state.inSearchMode ? `<td><button type="button" class="goto-folder-btn" data-goto-parent="${esc(parentOfPath(e.path))}" data-goto-file="${esc(e.path)}">В папку</button></td>` : ""}
            </tr>`;
          })
          .join("")}</tbody>
      </table>`;
    } else {
      const large = state.viewMode === "large";
      container.innerHTML = `${bannerHtml}<div class="file-grid ${large ? "large" : ""}">${list
        .map((e, i) => {
          const sel = state.selected.has(e.path) ? "selected" : "";
          const cut = cutSet.has(e.path) ? "cut" : "";
          const cat = fileCategory(e);
          return `<div class="grid-card ${sel} ${cut}" style="--i:${i}" data-path="${esc(e.path)}" data-dir="${e.is_dir}" data-name="${esc(e.name)}" title="${esc(e.name)}">
            ${renderGridMediaHtml(e)}
            <div class="grid-name">${highlightMatch(e.name, q)}${inlineTagDots(e.path)}</div>
            <div class="grid-meta"><span class="type-dot cat-${cat}"></span>${e.is_dir ? "Папка" : fmtSize(e.size_bytes)}</div>
          </div>`;
        })
        .join("")}</div>`;
    }

    bindBannerButtons();
    const selSize = list.filter((e) => state.selected.has(e.path) && !e.is_dir).reduce((s, e) => s + (e.size_bytes || 0), 0);
    const selLabel = state.selected.size ? `  ·  Выбрано: ${state.selected.size}${selSize ? ` (${fmtSize(selSize)})` : ""}` : "";
    document.getElementById("status-left").textContent = `Элементов: ${list.length}${selLabel}`;
    const totalFilesSize = list.reduce((s, e) => s + (e.is_dir ? 0 : e.size_bytes), 0);
    document.getElementById("status-right").textContent = totalFilesSize ? `Файлы: ${fmtSize(totalFilesSize)}` : "";
    updateSelectionDock();
    fetchMissingIcons(list);
    if (state.viewMode !== "details" && !state.inSearchMode) fetchThumbnails(list);
  }

  function bindBannerButtons() {
    document.getElementById("btn-stop-search")?.addEventListener("click", () => {
      invoke("cancel_search").catch(() => {});
      setSearching(false);
    });
    document.getElementById("btn-clear-search-banner")?.addEventListener("click", clearSearch);
    document.getElementById("btn-deep-now")?.addEventListener("click", () => runDeepSearch(state.searchQuery));
    document.getElementById("btn-reset-filters")?.addEventListener("click", () => {
      state.categoryFilter = "all";
      document.querySelectorAll(".filter-chip").forEach((c) => c.classList.toggle("active", c.dataset.cat === "all"));
      clearSearch();
    });
    document.querySelectorAll("[data-goto-parent]").forEach((btn) => {
      btn.addEventListener("click", (ev) => {
        ev.stopPropagation();
        const dir = btn.dataset.gotoParent;
        const file = btn.dataset.gotoFile;
        clearSearch(false);
        navigate(dir, true, "fwd", file);
      });
    });
  }

  function clearSearch(rerender = true) {
    state.searchSeq++;
    invoke("cancel_search").catch(() => {});
    setSearching(false);
    state.searchQuery = "";
    state.inSearchMode = false;
    state.entries = state.dirEntries.slice();
    document.getElementById("search-input").value = "";
    document.getElementById("search-clear-btn").classList.add("hidden");
    if (rerender) renderEntries();
  }

  async function runDeepSearch(rawQuery) {
    const q = (rawQuery || "").trim();
    if (!q) { clearSearch(); return; }
    saveSearchHistory(q);
    const tab = activeTab();
    const isHome = tab.path === "HOME" || tab.path === "GALLERY" || tab.path.startsWith("TAG:");
    const roots = isHome
      ? Array.from(new Set([
          ...(state.sidebar.known_folders || []).map((f) => f.path),
          ...(state.sidebar.drives || []).map((d) => d.path),
        ]))
      : [tab.path];
    const mySeq = ++state.searchSeq;
    state.inSearchMode = true;
    state.entries = [];
    setSearching(true);
    renderEntries();
    try {
      const res = await invoke("search_directory", {
        roots,
        query: q,
        maxResults: 300,
        skipJunk: state.skipJunk,
      });
      if (mySeq !== state.searchSeq) return;
      state.entries = res.entries || [];
      state.searchMeta = { scanned: res.scanned_dirs || 0, truncated: Boolean(res.truncated), cancelled: Boolean(res.cancelled) };
      setSearching(false);
      renderEntries();
    } catch (err) {
      if (mySeq !== state.searchSeq) return;
      setSearching(false);
      toast(`${err}`, "err");
      renderEntries();
    }
  }

  async function renderRightPane() {
    if (!state.dualPane) return;
    const rc = document.getElementById("view-container-right");
    document.getElementById("pane-right-label").textContent = state.rightPath === "HOME" ? "Этот компьютер" : state.rightPath;
    if (state.rightPath === "HOME") {
      rc.innerHTML = buildHomeMarkup(state.sidebar.drives || [], state.sidebar.known_folders || [], true);
      return;
    }
    try {
      const listing = await invoke("list_directory", { path: state.rightPath, showHidden: state.showHidden });
      state.rightPath = listing.path;
      state.rightEntries = listing.entries;
      document.getElementById("pane-right-label").textContent = listing.path;
      rc.innerHTML = `<table class="file-table">
        <thead><tr>
          <th style="width:auto">Имя</th>
          <th class="num" style="width:88px">Размер</th>
        </tr></thead>
        <tbody>${sortEntries(listing.entries)
          .map((e, i) => `<tr class="file-row" style="--i:${i}" data-rpath="${esc(e.path)}" data-dir="${e.is_dir}" data-name="${esc(e.name)}">
            <td><div class="name-cell">${renderIconHtml(e, false)}<span class="file-name-text">${esc(e.name)}</span></div></td>
            <td class="num muted">${e.is_dir ? "Папка" : fmtSize(e.size_bytes)}</td>
          </tr>`)
          .join("")}</tbody>
      </table>`;
      fetchMissingIcons(listing.entries);
    } catch (err) {
      rc.innerHTML = `<div class="empty-state">${esc(err)}</div>`;
    }
  }

  function playViewMorph() {
    if (prefs.anim === "off") return;
    const vc = document.getElementById("view-container");
    vc.classList.remove("view-morph", "nav-enter-fwd", "nav-enter-back", "nav-enter-fade");
    void vc.offsetWidth;
    vc.classList.add("view-morph");
  }

  function playNavAnimation(dir = "fade") {
    if (prefs.anim === "off") return;
    const vc = document.getElementById("view-container");
    vc.classList.remove("nav-enter-fwd", "nav-enter-back", "nav-enter-fade", "view-morph", "is-navigating");
    void vc.offsetWidth;
    vc.classList.add("is-navigating", dir === "back" ? "nav-enter-back" : dir === "fwd" ? "nav-enter-fwd" : "nav-enter-fade");
    setTimeout(() => vc.classList.remove("is-navigating"), 280);
  }

  async function updateGitBadge(dir) {
    const el = document.getElementById("git-badge");
    if (!dir || dir === "HOME") { el.classList.add("hidden"); return; }
    try {
      const branch = await invoke("get_git_branch", { dir });
      if (branch) {
        el.textContent = `git: ${branch}`;
        el.classList.remove("hidden");
      } else {
        el.classList.add("hidden");
      }
    } catch { el.classList.add("hidden"); }
  }

  function renderTagView(tagId) {
    const tag = state.tags.find((t) => t.id === tagId);
    const vc = document.getElementById("view-container");
    if (!tag) { vc.innerHTML = '<div class="empty-state">Тэг не найден</div>'; return; }
    const items = (tag.items || []).slice().sort((a, b) => (b.is_dir ? 1 : 0) - (a.is_dir ? 1 : 0));
    vc.innerHTML = `<div class="home-canvas">
      <div class="tag-view-header">
        <div style="display:flex;align-items:center;gap:10px">
          <span class="tag-dot" style="width:12px;height:12px;background:${tag.color}"></span>
          <h3 style="margin:0;font-size:17px">${esc(tag.name)}</h3>
          <span class="meta-badge">${items.length} эл.</span>
        </div>
        <div style="display:flex;gap:6px">
          ${items.some((i) => i.is_dir) ? '<button id="tag-open-all-btn" class="cmd-btn" type="button">Открыть все папки во вкладках</button>' : ""}
          <button id="tag-rename-btn" class="cmd-btn" type="button">Переименовать</button>
          <button id="tag-delete-btn" class="cmd-btn danger" type="button">Удалить тэг</button>
        </div>
      </div>
      ${items.length
        ? `<div class="tag-grid">${items.map((it) => `
            <div class="tag-item-card" data-tag-open="${esc(it.path)}" data-tag-dir="${it.is_dir}">
              ${it.is_dir ? SVG.folder : SVG.file}
              <div class="meta"><strong>${esc(it.name || tabTitleForPath(it.path))}</strong><span>${esc(it.path)}</span></div>
              <button class="pane-mini-btn" type="button" data-tag-rem="${esc(it.path)}" title="Убрать из тэга">×</button>
            </div>`).join("")}</div>`
        : '<div class="empty-state">Перетащите любую папку или файл на этот тэг слева (или через ПКМ → Тэги…)</div>'}
    </div>`;
    vc.querySelectorAll("[data-tag-rem]").forEach((b) => {
      b.addEventListener("click", (ev) => { ev.stopPropagation(); toggleTagForPath(b.dataset.tagRem, tagId, false); });
    });
    vc.querySelectorAll("[data-tag-open]").forEach((card) => {
      card.addEventListener("click", () => openItemSmart(card.dataset.tagOpen, card.dataset.tagDir === "true"));
    });
    document.getElementById("tag-open-all-btn")?.addEventListener("click", () => {
      items.filter((i) => i.is_dir).forEach((d) => createTab(d.path));
    });
    document.getElementById("tag-rename-btn")?.addEventListener("click", () => {
      openPrompt("Новое название тэга", tag.name, (nm) => {
        tag.name = nm; saveTags(); renderSidebar(); renderTabs(); renderTagView(tagId);
      });
    });
    document.getElementById("tag-delete-btn")?.addEventListener("click", () => {
      state.tags = state.tags.filter((x) => x.id !== tagId);
      saveTags(); renderSidebar(); navigate("HOME", true);
    });
  }

  async function navigate(targetPath, pushHistory = true, navDir = "fwd", selectFile = null) {
    const tab = activeTab();
    const cleaned = !targetPath || targetPath === "HOME" ? "HOME" : targetPath.trim();
    state.selected.clear();
    state.lastSelectedIdx = -1;
    state.searchQuery = "";
    state.inSearchMode = false;
    state.searchSeq++;
    invoke("cancel_search").catch(() => {});
    setSearching(false);
    document.getElementById("search-clear-btn")?.classList.add("hidden");
    state.categoryFilter = "all";
    document.querySelectorAll(".filter-chip").forEach((c) => c.classList.toggle("active", c.dataset.cat === "all"));
    document.getElementById("search-input").value = "";

    if (pushHistory && tab.path !== cleaned) {
      tab.history = tab.history.slice(0, tab.histIdx + 1);
      tab.history.push(cleaned);
      tab.histIdx = tab.history.length - 1;
    }
    tab.path = cleaned;
    tab.title = tabTitleForPath(cleaned);
    saveTabs();

    renderTabs();
    renderBreadcrumbs(cleaned);
    renderSidebar();
    updateToolbar();
    syncPreviewVisibility();

    if (cleaned === "GALLERY") {
      const dirs = (state.sidebar.known_folders || [])
        .filter((f) => f.id === "pictures" || f.id === "downloads" || f.id === "videos")
        .map((f) => f.path);
      state.galleryEntries = await invoke("list_gallery_media", { dirs, maxItems: 200 }).catch(() => []);
      state.entries = state.galleryEntries;
      renderEntries();
      playNavAnimation(navDir);
      clearPreview();
      updateGitBadge(null);
      return;
    }
    if (cleaned.startsWith("TAG:")) {
      renderTagView(cleaned.slice(4));
      playNavAnimation(navDir);
      clearPreview();
      updateGitBadge(null);
      return;
    }

    if (cleaned === "HOME") {
      state.sidebar = await invoke("get_sidebar_data");
      renderSidebar();
      renderHomeView();
      playNavAnimation(navDir);
      clearPreview();
      updateGitBadge(null);
      return;
    }

    try {
      const listing = await invoke("list_directory", { path: cleaned, showHidden: state.showHidden });
      tab.path = listing.path;
      tab.title = tabTitleForPath(listing.path);
      state.dirEntries = listing.entries;
      state.entries = listing.entries;
      saveTabs();
      renderTabs();
      renderBreadcrumbs(listing.path);
      renderEntries();
      playNavAnimation(navDir);
      clearPreview();
      updateGitBadge(listing.path);
      if (selectFile) {
        const hit = state.entries.find((e) => e.path.toLowerCase() === selectFile.toLowerCase());
        if (hit) {
          state.selected.add(hit.path);
          syncSelectionClasses();
          updatePreview(hit.path);
        }
      }
    } catch (err) {
      toast(`${err}`, "err", 5000);
    }
  }

  function clearPreview() {
    document.getElementById("preview-quicklook-btn").classList.add("hidden");
    document.getElementById("preview-body").innerHTML = '<div class="preview-empty">Выберите файл для предпросмотра</div>';
  }

  function highlightCode(src) {
    const escaped = esc(src);
    return escaped
      .replace(/(\/\/[^\n]*|#[^\n]*)/g, '<span class="tok-com">$1</span>')
      .replace(/(&quot;(?:[^&]|&(?!quot;))*?&quot;)/g, '<span class="tok-str">$1</span>')
      .replace(/\b(fn|let|mut|pub|struct|enum|impl|use|mod|return|if|else|match|for|while|loop|async|await|const|var|function|class|export|import|from|try|catch|def|true|false|null|None|Some|Ok|Err)\b/g, '<span class="tok-kw">$1</span>')
      .replace(/\b(\d+(?:\.\d+)?)\b/g, '<span class="tok-num">$1</span>');
  }

  function renderSimpleMarkdown(md) {
    const lines = esc(md).split(/\r?\n/);
    let html = "";
    let inPre = false;
    for (const ln of lines) {
      if (ln.startsWith("```")) {
        html += inPre ? "</pre>" : "<pre>";
        inPre = !inPre;
        continue;
      }
      if (inPre) { html += `${ln}\n`; continue; }
      if (ln.startsWith("### ")) html += `<h3>${ln.slice(4)}</h3>`;
      else if (ln.startsWith("## ")) html += `<h2>${ln.slice(3)}</h2>`;
      else if (ln.startsWith("# ")) html += `<h1>${ln.slice(2)}</h1>`;
      else if (ln.startsWith("- ") || ln.startsWith("* ")) html += `<div>• ${ln.slice(2)}</div>`;
      else html += `<div>${ln || "&nbsp;"}</div>`;
    }
    if (inPre) html += "</pre>";
    return html.replace(/`([^`]+)`/g, "<code>$1</code>");
  }

  function renderCsvTable(csvText) {
    const rows = String(csvText || "").split(/\r?\n/).filter((l) => l.length > 0).slice(0, 80);
    if (!rows.length) return '<div class="preview-empty">Пустой CSV файл</div>';
    const parseLine = (line) => {
      const sep = line.includes(";") && !line.includes(",") ? ";" : ",";
      const cells = [];
      let cur = "", inQ = false;
      for (let i = 0; i < line.length; i++) {
        const ch = line[i];
        if (ch === '"') { inQ = !inQ; continue; }
        if (ch === sep && !inQ) { cells.push(cur); cur = ""; continue; }
        cur += ch;
      }
      cells.push(cur);
      return cells.slice(0, 20);
    };
    const head = parseLine(rows[0]);
    const body = rows.slice(1).map(parseLine);
    return `<div class="csv-preview-wrap"><table class="csv-table"><thead><tr>${head.map((h) => `<th>${esc(h)}</th>`).join("")}</tr></thead><tbody>${body.map((r) => `<tr>${r.map((c) => `<td>${esc(c)}</td>`).join("")}</tr>`).join("")}</tbody></table></div>`;
  }

  async function updatePreview(path) {
    if (!state.showPreview || !path) return;
    const body = document.getElementById("preview-body");
    try {
      const d = await invoke("get_file_preview", { path });
      document.getElementById("preview-quicklook-btn").classList.remove("hidden");
      if (d.kind === "image") {
        body.innerHTML = `<img class="preview-img" data-ql-open="${esc(d.path)}" src="${d.content}" alt="" />
          <div class="preview-title">${esc(d.name)}</div>
          <div class="preview-meta"><span>Изображение</span><span>Размер: ${fmtSize(d.size_bytes)}</span></div>`;
      } else if (d.kind === "audio") {
        body.innerHTML = `<div class="preview-title">${esc(d.name)}</div>
          <audio controls src="${d.content}" style="width:100%"></audio>
          <div class="preview-meta"><span>Аудиофайл</span><span>Размер: ${fmtSize(d.size_bytes)}</span></div>`;
      } else if (d.kind === "text") {
        const lowName = d.name.toLowerCase();
        const isMd = lowName.endsWith(".md");
        const isCsv = lowName.endsWith(".csv");
        const badges = [d.encoding, d.line_ending, d.truncated ? "64 КБ" : ""].filter(Boolean)
          .map((b) => `<span class="meta-badge">${esc(b)}</span>`).join("");
        body.innerHTML = `<div class="preview-title">${esc(d.name)}</div>
          <div class="badge-row">${badges}<span class="meta-badge">${fmtSize(d.size_bytes)}</span></div>
          ${isCsv ? renderCsvTable(d.content.slice(0, 16000)) : isMd ? `<div class="ql-md" style="font-size:11.5px">${renderSimpleMarkdown(d.content.slice(0, 12000))}</div>` : `<pre class="preview-code">${highlightCode(d.content.slice(0, 16000))}</pre>`}`;
      } else if (d.kind === "dir") {
        body.innerHTML = `<div style="display:flex;justify-content:center;padding:18px 0">${SVG.folder.replace("viewBox", 'width="60" height="60" viewBox')}</div>
          <div class="preview-title">${esc(d.name)}</div>
          <div class="preview-meta"><span>${esc(d.content)}</span></div>`;
      } else {
        body.innerHTML = `<div class="preview-title">${esc(d.name)}</div>
          <div class="preview-meta"><span>${esc(d.mime)}</span><span>Размер: ${fmtSize(d.size_bytes)}</span></div>`;
      }
    } catch {}
  }

  function closeModalAnimated(id) {
    const el = document.getElementById(id);
    if (!el || el.classList.contains("hidden") || el.classList.contains("closing")) return;
    el.classList.add("closing");
    setTimeout(() => { el.classList.add("hidden"); el.classList.remove("closing"); }, 140);
  }

  async function openQuickLook(path) {
    if (!path) return;
    state.qlPath = path;
    state.qlText = "";
    const modal = document.getElementById("quicklook-modal");
    const body = document.getElementById("ql-body");
    document.getElementById("ql-title").textContent = tabTitleForPath(path);
    document.getElementById("ql-meta").textContent = path;
    document.getElementById("ql-copy-btn").classList.add("hidden");
    body.innerHTML = '<div class="preview-empty">Загрузка предпросмотра...</div>';
    modal.classList.remove("hidden", "closing");
    try {
      const d = await invoke("get_file_preview", { path });
      document.getElementById("ql-title").textContent = d.name;
      document.getElementById("ql-meta").textContent = `${fmtSize(d.size_bytes)}${d.encoding ? ` · ${d.encoding}` : ""}${d.line_ending ? ` · ${d.line_ending}` : ""}`;
      if (d.kind === "image") {
        body.innerHTML = `<img class="ql-img" src="${d.content}" alt="" />`;
      } else if (d.kind === "audio") {
        body.innerHTML = `<div style="padding:40px 20px;text-align:center"><audio controls autoplay src="${d.content}" style="width:100%;max-width:520px"></audio></div>`;
      } else if (d.kind === "text") {
        state.qlText = d.content;
        document.getElementById("ql-copy-btn").classList.remove("hidden");
        const lowName = d.name.toLowerCase();
        const isMd = lowName.endsWith(".md");
        const isCsv = lowName.endsWith(".csv");
        body.innerHTML = isCsv
          ? renderCsvTable(d.content)
          : isMd
          ? `<div class="ql-md">${renderSimpleMarkdown(d.content)}</div>`
          : `<pre class="preview-code" style="max-height:none">${highlightCode(d.content)}</pre>`;
      } else {
        body.innerHTML = `<div class="preview-empty">${esc(d.content || d.mime || "Нет встроенного предпросмотра")}</div>`;
      }
    } catch (err) {
      body.innerHTML = `<div class="preview-empty">${esc(err)}</div>`;
    }
  }

  function openPrompt(title, defaultVal, cb) {
    state.promptCb = cb;
    document.getElementById("prompt-title").textContent = title;
    const input = document.getElementById("prompt-input");
    input.value = defaultVal;
    document.getElementById("prompt-modal").classList.remove("hidden", "closing");
    setTimeout(() => { input.focus(); input.select(); }, 30);
  }

  function computeBatchPreview() {
    const paths = Array.from(state.selected);
    const find = document.getElementById("br-find").value;
    const replace = document.getElementById("br-replace").value;
    const prefix = document.getElementById("br-prefix").value;
    const suffix = document.getElementById("br-suffix").value;
    const numOn = document.getElementById("br-num-on").checked;
    const start = parseInt(document.getElementById("br-num-start").value || "1", 10) || 1;
    const rows = paths.slice(0, 6).map((p, idx) => {
      const e = state.entries.find((x) => x.path === p);
      const name = e ? e.name : tabTitleForPath(p);
      const isDir = e?.is_dir;
      const dot = !isDir ? name.lastIndexOf(".") : -1;
      let stem = dot > 0 ? name.slice(0, dot) : name;
      const ext = dot > 0 ? name.slice(dot) : "";
      if (find) stem = stem.split(find).join(replace);
      const numPart = numOn ? `_${String(start + idx).padStart(2, "0")}` : "";
      return `<div class="batch-prev-row"><span>${esc(name)}</span><span>→ ${esc(prefix + stem + suffix + numPart + ext)}</span></div>`;
    });
    if (paths.length > 6) rows.push(`<div class="muted">... и ещё ${paths.length - 6}</div>`);
    document.getElementById("br-preview").innerHTML = rows.join("");
  }

  function openBatchRenameModal() {
    ["br-find", "br-replace", "br-prefix", "br-suffix"].forEach((id) => { document.getElementById(id).value = ""; });
    document.getElementById("br-num-on").checked = false;
    document.getElementById("br-num-start").value = "1";
    computeBatchPreview();
    document.getElementById("batch-modal").classList.remove("hidden", "closing");
    setTimeout(() => document.getElementById("br-prefix").focus(), 30);
  }

  function openPropertiesModal(path) {
    window.REInspector.open(path);
  }

  function createTab(path = "HOME") {
    const id = ++tabCounter;
    state.tabs.push({ id, path, title: tabTitleForPath(path), history: [path], histIdx: 0 });
    state.activeTabId = id;
    saveTabs();
    navigate(path, false);
  }

  function closeTab(id) {
    if (state.tabs.length <= 1) return;
    const idx = state.tabs.findIndex((t) => t.id === id);
    const removed = state.tabs[idx];
    if (removed) state.closedTabs.push(removed.path);
    state.tabs = state.tabs.filter((t) => t.id !== id);
    if (state.activeTabId === id) {
      state.activeTabId = state.tabs[Math.max(0, idx - 1)].id;
    }
    saveTabs();
    navigate(activeTab().path, false);
  }

  async function doMoveOrCopy(sources, destDir, copy = false) {
    if (!sources.length || !destDir || destDir === "HOME") return;
    try {
      const records = await invoke("move_items", { sources, destDir, copy });
      if (!records.length) return;
      if (!copy) {
        state.undoStack.push(records.map((r) => ({ from: r.to, to: r.from })));
      }
      toast(copy ? `Скопировано: ${records.length} → ${tabTitleForPath(destDir)}` : `Перемещено: ${records.length} → ${tabTitleForPath(destDir)}`, "ok");
      await navigate(activeTab().path, false);
      if (state.dualPane) await renderRightPane();
    } catch (err) {
      toast(`${err}`, "err", 5000);
    }
  }

  async function doUndo() {
    const ops = state.undoStack.pop();
    if (!ops || !ops.length) return;
    let okCount = 0;
    for (const op of ops) {
      try {
        const dstDir = op.to.replace(/[\\/][^\\/]+$/, "");
        const dstName = tabTitleForPath(op.to);
        const srcDir = op.from.replace(/[\\/][^\\/]+$/, "");
        if (dstDir.toLowerCase() === srcDir.toLowerCase()) {
          await invoke("rename_item", { oldPath: op.from, newName: dstName });
        } else {
          await invoke("move_items", { sources: [op.from], destDir: dstDir, copy: false });
        }
        okCount++;
      } catch {}
    }
    toast(`Отменено операций: ${okCount}`, "ok");
    await navigate(activeTab().path, false);
    if (state.dualPane) await renderRightPane();
  }

  async function doDelete(permanent = false) {
    const paths = Array.from(state.selected);
    if (!paths.length) return;
    try {
      const cnt = await invoke("delete_items", { paths, permanent });
      toast(permanent ? `Удалено навсегда: ${cnt}` : `Перемещено в корзину: ${cnt}`, "ok");
      await navigate(activeTab().path, false);
      if (state.dualPane) await renderRightPane();
    } catch (err) { toast(`${err}`, "err", 5000); }
  }

  async function doPaste() {
    const tab = activeTab();
    if (tab.path === "HOME" || !state.clipboard.paths.length) return;
    try {
      const cnt = await invoke("paste_items", { sources: state.clipboard.paths, destDir: tab.path, isCut: state.clipboard.cut });
      if (state.clipboard.cut) state.clipboard = { paths: [], cut: false };
      toast(`Готово (${cnt} шт.)`, "ok");
      await navigate(tab.path, false);
      if (state.dualPane) await renderRightPane();
    } catch (err) { toast(`${err}`, "err", 5000); }
  }

  function buildPaletteItems() {
    const items = [
      { label: "Этот компьютер", hint: "Навигация", run: () => navigate("HOME", true) },
      { label: state.dualPane ? "Выключить две панели" : "Включить две панели (F3)", hint: "Вид", run: () => document.getElementById("btn-dual").click() },
      { label: "Новая вкладка (Ctrl+T)", hint: "Вкладки", run: () => createTab("HOME") },
      { label: "Новое окно Проводника", hint: "Окно", run: () => invoke("open_new_window", { path: activeTab().path }) },
      { label: "Открыть Диспетчер задач", hint: "Система", run: () => invoke("launch_task_manager") },
      { label: "Вид: Таблица", hint: "Вид", run: () => document.querySelector('.view-btn[data-view="details"]').click() },
      { label: "Вид: Плитки", hint: "Вид", run: () => document.querySelector('.view-btn[data-view="tiles"]').click() },
      { label: "Вид: Крупные значки", hint: "Вид", run: () => document.querySelector('.view-btn[data-view="large"]').click() },
      { label: "Тема: Обсидиан", hint: "Оформление", run: () => { prefs.theme = "obsidian"; applyPrefs(); } },
      { label: "Тема: Графит", hint: "Оформление", run: () => { prefs.theme = "slate"; applyPrefs(); } },
      { label: "Тема: OLED", hint: "Оформление", run: () => { prefs.theme = "oled"; applyPrefs(); } },
      { label: "Анимации: Сдержанные", hint: "Оформление", run: () => { prefs.anim = "subtle"; applyPrefs(); } },
      { label: "Анимации: Выразительные", hint: "Оформление", run: () => { prefs.anim = "vivid"; applyPrefs(); } },
      { label: "Анимации: Выключены", hint: "Оформление", run: () => { prefs.anim = "off"; applyPrefs(); } },
    ];
    for (const f of state.sidebar.known_folders || []) {
      items.push({ label: `Перейти: ${f.name}`, hint: f.path, run: () => navigate(f.path, true) });
    }
    for (const d of state.sidebar.drives || []) {
      items.push({ label: `Диск ${d.path} (${d.label || d.drive_type})`, hint: `${fmtSize(d.free_bytes)} своб.`, run: () => navigate(d.path, true) });
    }
    if (activeTab().path !== "HOME") {
      items.push({ label: "Открыть PowerShell здесь", hint: "Терминал", run: () => invoke("open_in_terminal", { dir: activeTab().path }) });
      items.push({ label: "Создать папку", hint: "Файлы", run: () => document.querySelector('#create-menu [data-create="folder"]').click() });
    }
    if (state.selected.size >= 2) {
      items.push({ label: "Массовое переименование", hint: `${state.selected.size} шт.`, run: openBatchRenameModal });
    }
    return items;
  }

  function renderPaletteList() {
    const q = document.getElementById("palette-input").value.trim().toLowerCase();
    const all = buildPaletteItems();
    state.paletteItems = q ? all.filter((i) => i.label.toLowerCase().includes(q) || (i.hint || "").toLowerCase().includes(q)) : all;
    state.paletteIdx = Math.min(state.paletteIdx, Math.max(0, state.paletteItems.length - 1));
    document.getElementById("palette-list").innerHTML = state.paletteItems.length
      ? state.paletteItems.map((it, idx) => `<button type="button" class="palette-item ${idx === state.paletteIdx ? "active" : ""}" data-pidx="${idx}"><span>${esc(it.label)}</span><small>${esc(it.hint || "")}</small></button>`).join("")
      : '<div class="empty-state" style="padding:20px">Ничего не найдено</div>';
  }

  function openPalette() {
    state.paletteIdx = 0;
    const input = document.getElementById("palette-input");
    input.value = "";
    renderPaletteList();
    document.getElementById("palette-modal").classList.remove("hidden", "closing");
    setTimeout(() => input.focus(), 20);
  }

  function clearDropHighlights() {
    document.querySelectorAll(".drop-target, .drag-over-before, .drag-over-after").forEach((el) => {
      el.classList.remove("drop-target", "drag-over-before", "drag-over-after");
    });
  }

  function findDropTarget(x, y, draggedPathsSet) {
    const stack = document.elementsFromPoint(x, y);
    for (const el of stack) {
      const tagBtn = el.closest?.("[data-tag-drop]");
      if (tagBtn) {
        const t = state.tags.find((x) => x.id === tagBtn.dataset.tagDrop);
        if (t) return { el: tagBtn, tagId: t.id, label: `Тэг «${t.name}»` };
      }
      const tabEl = el.closest?.(".tab-item[data-tid]");
      if (tabEl) {
        const t = state.tabs.find((x) => x.id === Number(tabEl.dataset.tid));
        if (t && t.path !== "HOME" && t.path !== "GALLERY" && !t.path.startsWith("TAG:")) {
          return { el: tabEl, dir: t.path, label: t.title, tabId: t.id };
        }
      }
      const crumb = el.closest?.(".crumb[data-nav]");
      if (crumb && crumb.dataset.nav !== "HOME") {
        return { el: crumb, dir: crumb.dataset.nav, label: crumb.textContent };
      }
      const side = el.closest?.(".side-item[data-nav]");
      if (side && side.dataset.nav !== "HOME") {
        return { el: side, dir: side.dataset.nav, label: tabTitleForPath(side.dataset.nav) };
      }
      const dirRow = el.closest?.("[data-path][data-dir='true'], [data-rpath][data-dir='true']");
      if (dirRow) {
        const dirPath = dirRow.dataset.path || dirRow.dataset.rpath;
        if (!draggedPathsSet.has(dirPath)) {
          return { el: dirRow, dir: dirPath, label: dirRow.dataset.name || tabTitleForPath(dirPath) };
        }
      }
      if (state.dualPane) {
        const pr = el.closest?.("#pane-right");
        if (pr && state.rightPath !== "HOME") {
          return { el: pr, dir: state.rightPath, label: tabTitleForPath(state.rightPath) };
        }
      }
    }
    return null;
  }

  function bindSplitters() {
    const wire = (splitterId, getW, setW, invert = false) => {
      const sp = document.getElementById(splitterId);
      if (!sp) return;
      sp.addEventListener("pointerdown", (ev) => {
        ev.preventDefault();
        const startX = ev.clientX;
        const startW = getW();
        sp.classList.add("dragging");
        const onMove = (m) => {
          const dx = m.clientX - startX;
          setW(startW + (invert ? -dx : dx));
        };
        const onUp = () => {
          sp.classList.remove("dragging");
          window.removeEventListener("pointermove", onMove);
          window.removeEventListener("pointerup", onUp);
          saveJson("re_prefs", prefs);
        };
        window.addEventListener("pointermove", onMove);
        window.addEventListener("pointerup", onUp);
      });
    };
    wire("sidebar-splitter", () => prefs.sidebarW, (w) => {
      prefs.sidebarW = Math.max(150, Math.min(340, w));
      document.getElementById("sidebar").style.width = `${prefs.sidebarW}px`;
    });
    wire("preview-splitter", () => prefs.previewW, (w) => {
      prefs.previewW = Math.max(190, Math.min(480, w));
      document.getElementById("preview-pane").style.width = `${prefs.previewW}px`;
    }, true);
  }

  function bindEvents() {
    // Frameless window dragging & controls
    const titlebar = document.getElementById("titlebar");
    titlebar.addEventListener("mousedown", (ev) => {
      if (ev.button !== 0) return;
      if (ev.target.closest("button, .tab-item, .dropdown-menu")) return;
      invoke("start_window_drag").catch(() => {});
    });
    titlebar.addEventListener("dblclick", (ev) => {
      if (ev.target.closest("button, .tab-item, .dropdown-menu")) return;
      invoke("window_toggle_maximize").catch(() => {});
    });
    document.getElementById("win-min").addEventListener("click", () => invoke("window_minimize"));
    document.getElementById("win-max").addEventListener("click", () => invoke("window_toggle_maximize"));
    document.getElementById("win-close").addEventListener("click", () => invoke("window_close"));

    // Pointer-based Tab Reorder & Tear-Out into New Window
    const tabsBar = document.getElementById("tabs-bar");
    tabsBar.addEventListener("pointerdown", (ev) => {
      if (ev.button === 1) {
        const t = ev.target.closest(".tab-item[data-tid]");
        if (t) { ev.preventDefault(); closeTab(Number(t.dataset.tid)); }
        return;
      }
      if (ev.button !== 0 || ev.target.closest(".tab-close")) return;
      const tabEl = ev.target.closest(".tab-item[data-tid]");
      if (!tabEl) return;
      state.tabDrag = { tid: Number(tabEl.dataset.tid), sx: ev.clientX, sy: ev.clientY, active: false, tearout: false, insertIdx: -1 };
    });

    tabsBar.addEventListener("click", (ev) => {
      const closeBtn = ev.target.closest("button[data-close-tid]");
      if (closeBtn) { ev.stopPropagation(); closeTab(Number(closeBtn.dataset.closeTid)); return; }
      const tabEl = ev.target.closest(".tab-item[data-tid]");
      if (!tabEl) return;
      state.activeTabId = Number(tabEl.dataset.tid);
      navigate(activeTab().path, false);
    });

    tabsBar.addEventListener("contextmenu", (ev) => {
      const tabEl = ev.target.closest(".tab-item[data-tid]");
      if (!tabEl) return;
      ev.preventDefault();
      state.ctxTabId = Number(tabEl.dataset.tid);
      const m = document.getElementById("tab-ctx-menu");
      m.classList.remove("hidden");
      m.style.left = `${Math.min(ev.clientX, window.innerWidth - 220)}px`;
      m.style.top = `${Math.min(ev.clientY, window.innerHeight - 160)}px`;
    });

    document.getElementById("tab-ctx-menu").addEventListener("click", (ev) => {
      const btn = ev.target.closest("button");
      const m = document.getElementById("tab-ctx-menu");
      m.classList.add("hidden");
      const t = state.tabs.find((x) => x.id === state.ctxTabId);
      if (!btn || !t) return;
      if (btn.dataset.tact === "dup") createTab(t.path);
      else if (btn.dataset.tact === "tearout") {
        invoke("open_new_window", { path: t.path });
        if (state.tabs.length > 1) closeTab(t.id);
      } else if (btn.dataset.tact === "close-others") {
        state.tabs = [t]; state.activeTabId = t.id; saveTabs(); navigate(t.path, false);
      } else if (btn.dataset.tact === "close-right") {
        const idx = state.tabs.findIndex((x) => x.id === t.id);
        state.tabs = state.tabs.slice(0, idx + 1);
        if (!state.tabs.some((x) => x.id === state.activeTabId)) state.activeTabId = t.id;
        saveTabs(); renderTabs();
      }
    });

    // Global Pointer Move/Up for BOTH Tab Drag and File Drag-and-Drop
    const ghost = document.getElementById("drag-ghost");
    const ghostMode = document.getElementById("drag-ghost-mode");
    const ghostText = document.getElementById("drag-ghost-text");
    const ghostTarget = document.getElementById("drag-ghost-target");

    window.addEventListener("pointermove", (ev) => {
      if (state.tabDrag) {
        const td = state.tabDrag;
        const dx = ev.clientX - td.sx;
        const dy = ev.clientY - td.sy;
        if (!td.active && Math.hypot(dx, dy) >= 7) td.active = true;
        if (!td.active) return;
        clearDropHighlights();
        const tbRect = titlebar.getBoundingClientRect();
        td.tearout = ev.clientY > tbRect.bottom + 50;
        if (td.tearout) {
          ghost.classList.remove("hidden");
          ghostMode.textContent = "Новое окно";
          ghostMode.className = "drag-mode tearout";
          const tab = state.tabs.find((x) => x.id === td.tid);
          ghostText.textContent = tab ? tab.title : "Вкладка";
          ghostTarget.textContent = "";
          ghost.style.left = `${ev.clientX}px`;
          ghost.style.top = `${ev.clientY}px`;
        } else {
          ghost.classList.add("hidden");
          const tabEls = Array.from(tabsBar.querySelectorAll(".tab-item[data-tid]"));
          td.insertIdx = -1;
          for (let i = 0; i < tabEls.length; i++) {
            const r = tabEls[i].getBoundingClientRect();
            if (ev.clientX >= r.left && ev.clientX <= r.right) {
              if (ev.clientX < r.left + r.width / 2) {
                tabEls[i].classList.add("drag-over-before");
                td.insertIdx = i;
              } else {
                tabEls[i].classList.add("drag-over-after");
                td.insertIdx = i + 1;
              }
              break;
            }
          }
        }
        return;
      }

      if (state.fileDrag) {
        const fd = state.fileDrag;
        if (!fd.active && Math.hypot(ev.clientX - fd.sx, ev.clientY - fd.sy) >= 7) {
          fd.active = true;
        }
        if (!fd.active) return;
        clearDropHighlights();
        const drop = findDropTarget(ev.clientX, ev.clientY, fd.set);
        fd.drop = drop;
        const copy = ev.ctrlKey;
        ghost.classList.remove("hidden");
        ghost.style.left = `${ev.clientX}px`;
        ghost.style.top = `${ev.clientY}px`;
        ghostMode.textContent = copy ? "Копировать" : "Переместить";
        ghostMode.className = `drag-mode ${copy ? "copy" : ""}`;
        ghostText.textContent = fd.paths.length === 1 ? tabTitleForPath(fd.paths[0]) : `${fd.paths.length} эл.`;
        if (drop) {
          drop.el.classList.add("drop-target");
          ghostTarget.textContent = `→ ${drop.label}`;
          if (drop.tabId && drop.tabId !== fd.hoverTabId) {
            clearTimeout(fd.hoverTimer);
            fd.hoverTabId = drop.tabId;
            if (drop.tabId !== state.activeTabId) {
              fd.hoverTimer = setTimeout(() => {
                if (state.fileDrag?.hoverTabId === drop.tabId) {
                  state.activeTabId = drop.tabId;
                  navigate(activeTab().path, false);
                }
              }, 550);
            }
          }
        } else {
          ghostTarget.textContent = "";
          clearTimeout(fd.hoverTimer);
          fd.hoverTabId = null;
        }
      }
    });

    window.addEventListener("pointerup", (ev) => {
      if (state.tabDrag) {
        const td = state.tabDrag;
        state.tabDrag = null;
        ghost.classList.add("hidden");
        clearDropHighlights();
        if (td.active) {
          if (td.tearout) {
            const t = state.tabs.find((x) => x.id === td.tid);
            if (t) {
              invoke("open_new_window", { path: t.path });
              if (state.tabs.length > 1) closeTab(t.id);
            }
          } else if (td.insertIdx >= 0) {
            const fromIdx = state.tabs.findIndex((x) => x.id === td.tid);
            if (fromIdx >= 0) {
              const [moved] = state.tabs.splice(fromIdx, 1);
              const targetIdx = td.insertIdx > fromIdx ? td.insertIdx - 1 : td.insertIdx;
              state.tabs.splice(Math.max(0, Math.min(state.tabs.length, targetIdx)), 0, moved);
              saveTabs(); renderTabs();
            }
          }
        }
      }

      if (state.fileDrag) {
        const fd = state.fileDrag;
        clearTimeout(fd.hoverTimer);
        state.fileDrag = null;
        ghost.classList.add("hidden");
        clearDropHighlights();
        if (fd.active) {
          state.justDragged = true;
          setTimeout(() => { state.justDragged = false; }, 120);
          if (fd.drop?.tagId) {
            addPathsToTag(fd.paths, fd.drop.tagId);
          } else if (fd.drop?.dir) {
            doMoveOrCopy(fd.paths, fd.drop.dir, ev.ctrlKey);
          }
        }
      }
    });

    // Top Strip buttons
    document.getElementById("new-tab-btn").addEventListener("click", () => createTab("HOME"));
    document.getElementById("cmd-palette-btn").addEventListener("click", openPalette);
    document.getElementById("open-tm-btn").addEventListener("click", () => invoke("launch_task_manager"));

    const prefsBtn = document.getElementById("prefs-btn");
    const prefsMenu = document.getElementById("prefs-menu");
    prefsBtn.addEventListener("click", (ev) => { ev.stopPropagation(); prefsMenu.classList.toggle("hidden"); });
    prefsMenu.addEventListener("click", (ev) => {
      const b = ev.target.closest("button");
      if (!b) return;
      if (b.dataset.theme) { prefs.theme = b.dataset.theme; applyPrefs(true); }
      else if (b.dataset.accent) { prefs.accent = b.dataset.accent; applyPrefs(); }
      else if (b.dataset.anim) { prefs.anim = b.dataset.anim; applyPrefs(); }
      else if (b.dataset.pref === "compact") { prefs.compact = !prefs.compact; applyPrefs(); }
      else if (b.dataset.pref === "all-themes") { openThemesModal(); }
      else if (b.dataset.pref === "open-taskbar") { invoke("open_rust_taskbar").catch((e) => toast(`${e}`, "err")); }
      else if (b.dataset.pref === "focus") { document.body.classList.toggle("focus-mode"); }
      else if (b.dataset.pref === "hotkeys") { document.getElementById("hotkeys-modal").classList.remove("hidden", "closing"); }
      else if (b.dataset.pref === "new-window") { invoke("open_new_window", { path: activeTab().path }); }
      prefsMenu.classList.add("hidden");
    });

    // Sidebar, Breadcrumbs & Home click
    document.addEventListener("click", (ev) => {
      const unpin = ev.target.closest("[data-unpin]");
      if (unpin) {
        ev.stopPropagation();
        const target = unpin.dataset.unpin;
        state.pinned = state.pinned.filter((p) => p !== target);
        saveJson("re_pinned", state.pinned);
        renderSidebar();
        return;
      }
      const qlOpen = ev.target.closest("[data-ql-open]");
      if (qlOpen) { openQuickLook(qlOpen.dataset.qlOpen); return; }
      const nav = ev.target.closest("[data-nav]");
      if (nav) { navigate(nav.dataset.nav, true); return; }
      const openDir = ev.target.closest("[data-open-dir]");
      if (openDir) {
        if (openDir.closest("#pane-right")) {
          state.rightPath = openDir.dataset.openDir;
          renderRightPane();
        } else {
          navigate(openDir.dataset.openDir, true);
        }
      }
    });

    // Filter chips
    document.getElementById("filter-chips").addEventListener("click", (ev) => {
      const chip = ev.target.closest(".filter-chip");
      if (!chip) return;
      state.categoryFilter = chip.dataset.cat;
      document.querySelectorAll(".filter-chip").forEach((c) => c.classList.toggle("active", c === chip));
      renderEntries();
    });

    // Nav arrows
    document.getElementById("btn-back").addEventListener("click", () => {
      const t = activeTab();
      if (t.histIdx > 0) { t.histIdx--; navigate(t.history[t.histIdx], false, "back"); }
    });
    document.getElementById("btn-fwd").addEventListener("click", () => {
      const t = activeTab();
      if (t.histIdx < t.history.length - 1) { t.histIdx++; navigate(t.history[t.histIdx], false, "fwd"); }
    });
    document.getElementById("btn-up").addEventListener("click", () => {
      const t = activeTab();
      if (t.path === "HOME") return;
      const cleaned = t.path.replace(/[\\/]+$/, "");
      const idx = Math.max(cleaned.lastIndexOf("\\"), cleaned.lastIndexOf("/"));
      if (idx <= 2) navigate("HOME", true, "back");
      else navigate(cleaned.slice(0, idx), true, "back");
    });
    document.getElementById("btn-refresh").addEventListener("click", () => {
      refreshSidebarData();
      navigate(activeTab().path, false);
      if (state.dualPane) renderRightPane();
    });

    // Mouse4 / Mouse5 back & forward
    window.addEventListener("mouseup", (ev) => {
      if (ev.button === 3) document.getElementById("btn-back").click();
      else if (ev.button === 4) document.getElementById("btn-fwd").click();
    });

    // Address bar
    const addrBar = document.getElementById("address-bar");
    const addrInput = document.getElementById("address-input");
    const bc = document.getElementById("breadcrumbs");
    const openAddrEdit = () => {
      bc.classList.add("hidden"); addrInput.classList.remove("hidden");
      addrInput.value = activeTab().path === "HOME" ? "" : activeTab().path;
      addrInput.focus(); addrInput.select();
    };
    const closeAddrEdit = () => { addrInput.classList.add("hidden"); bc.classList.remove("hidden"); };
    addrBar.addEventListener("click", (ev) => { if (!ev.target.closest(".crumb")) openAddrEdit(); });
    addrInput.addEventListener("keydown", (ev) => {
      if (ev.key === "Enter") { const val = addrInput.value.trim(); closeAddrEdit(); navigate(val || "HOME", true); }
      else if (ev.key === "Escape") closeAddrEdit();
    });
    addrInput.addEventListener("blur", closeAddrEdit);

    // Smart Universal Search
    const searchInput = document.getElementById("search-input");
    const searchClear = document.getElementById("search-clear-btn");
    const searchHist = document.getElementById("search-history-menu");
    let searchTimer = null;

    const renderSearchHistory = () => {
      if (!state.searchHistory.length) { searchHist.classList.add("hidden"); return; }
      searchHist.innerHTML = `<div class="menu-section-title">Недавние запросы</div>` +
        state.searchHistory.map((q) => `<button type="button" data-hq="${esc(q)}">${esc(q)}</button>`).join("");
      searchHist.classList.remove("hidden");
    };

    searchInput.addEventListener("focus", () => {
      if (!searchInput.value.trim() && state.searchHistory.length) renderSearchHistory();
    });
    searchInput.addEventListener("blur", () => setTimeout(() => searchHist.classList.add("hidden"), 160));
    searchHist.addEventListener("click", (ev) => {
      const b = ev.target.closest("[data-hq]"); if (!b) return;
      searchInput.value = b.dataset.hq;
      state.searchQuery = b.dataset.hq;
      searchClear.classList.remove("hidden");
      searchHist.classList.add("hidden");
      runDeepSearch(state.searchQuery);
    });
    searchClear.addEventListener("click", () => { clearSearch(); searchInput.focus(); });
    searchInput.addEventListener("keydown", (ev) => {
      if (ev.key === "Enter") {
        ev.preventDefault();
        searchHist.classList.add("hidden");
        clearTimeout(searchTimer);
        if (searchInput.value.trim()) runDeepSearch(searchInput.value);
      } else if (ev.key === "Escape") {
        ev.preventDefault();
        searchHist.classList.add("hidden");
        if (searchInput.value.trim()) clearSearch();
        else searchInput.blur();
      }
    });
    searchInput.addEventListener("input", () => {
      state.searchQuery = searchInput.value;
      const hasText = Boolean(state.searchQuery.trim());
      searchClear.classList.toggle("hidden", !hasText);
      if (hasText) searchHist.classList.add("hidden");
      clearTimeout(searchTimer);

      if (!hasText) {
        clearSearch();
        return;
      }
      const tab = activeTab();
      if (tab.path === "HOME" || state.deepSearch) {
        searchTimer = setTimeout(() => runDeepSearch(state.searchQuery), 300);
      } else {
        state.inSearchMode = false;
        state.entries = state.dirEntries.slice();
        renderEntries();
      }
    });
    document.getElementById("search-junk-btn")?.addEventListener("click", (ev) => {
      state.skipJunk = !state.skipJunk;
      ev.currentTarget.classList.toggle("active", state.skipJunk);
      if (state.inSearchMode && state.searchQuery.trim()) runDeepSearch(state.searchQuery);
    });
    document.getElementById("search-deep-btn").addEventListener("click", (ev) => {
      state.deepSearch = !state.deepSearch;
      ev.currentTarget.classList.toggle("active", state.deepSearch);
      if (state.searchQuery.trim()) {
        if (state.deepSearch) runDeepSearch(state.searchQuery);
        else { state.inSearchMode = false; state.entries = state.dirEntries.slice(); renderEntries(); }
      }
    });

    // Command bar
    const createBtn = document.getElementById("btn-create");
    const createMenu = document.getElementById("create-menu");
    createBtn.addEventListener("click", (ev) => { ev.stopPropagation(); createMenu.classList.toggle("hidden"); });
    createMenu.querySelectorAll("button").forEach((b) =>
      b.addEventListener("click", () => {
        createMenu.classList.add("hidden");
        const kind = b.dataset.create;
        if (kind === "template") {
          const curDir = activeTab().path;
          if (!curDir || curDir === "HOME" || curDir === "GALLERY" || curDir.startsWith("TAG:")) {
            toast("Откройте обычную папку для создания файла", "err");
            return;
          }
          const defName = b.dataset.tmpl || "file.txt";
          const content = b.dataset.content || "";
          openPrompt(`Создать ${defName}`, defName, async (name) => {
            try {
              const targetPath = `${curDir}\\${name}`;
              if (content) {
                const b64 = btoa(unescape(encodeURIComponent(content)));
                await invoke("save_base64_file", { destPath: targetPath, dataBase64: b64 });
              } else {
                await invoke("create_file", { parent: curDir, name });
              }
              toast(`Создано: ${name}`, "ok");
              navigate(curDir, false);
            } catch (err) { toast(`${err}`, "err"); }
          });
          return;
        }
        const isDir = kind === "folder";
        openPrompt(isDir ? "Новая папка" : "Новый файл", isDir ? "Новая папка" : "Новый документ.txt", async (name) => {
          try {
            await invoke(isDir ? "create_folder" : "create_file", { parent: activeTab().path, name });
            toast(isDir ? "Папка создана" : "Файл создан", "ok");
            navigate(activeTab().path, false);
          } catch (err) { toast(`${err}`, "err"); }
        });
      })
    );

    document.getElementById("btn-cut").addEventListener("click", () => {
      state.clipboard = { paths: Array.from(state.selected), cut: true };
      toast(`Вырезано: ${state.clipboard.paths.length}`); syncSelectionClasses();
    });
    document.getElementById("btn-copy").addEventListener("click", () => {
      state.clipboard = { paths: Array.from(state.selected), cut: false };
      toast(`Скопировано: ${state.clipboard.paths.length}`); syncSelectionClasses();
    });
    document.getElementById("btn-paste").addEventListener("click", doPaste);
    document.getElementById("btn-undo").addEventListener("click", doUndo);
    document.getElementById("btn-rename").addEventListener("click", () => {
      if (state.selected.size >= 2) { openBatchRenameModal(); return; }
      const p = Array.from(state.selected)[0];
      if (!p) return;
      const e = state.entries.find((x) => x.path === p);
      openPrompt("Переименовать", e ? e.name : "", async (newName) => {
        try {
          const next = await invoke("rename_item", { oldPath: p, newName });
          state.undoStack.push([{ from: next, to: p }]);
          toast("Переименовано", "ok");
          navigate(activeTab().path, false);
        } catch (err) { toast(`${err}`, "err"); }
      });
    });
    document.getElementById("btn-delete").addEventListener("click", () => doDelete(false));
    document.getElementById("btn-props").addEventListener("click", () => {
      const p = Array.from(state.selected)[0];
      if (p) openPropertiesModal(p);
    });
    document.getElementById("btn-zip").addEventListener("click", () => {
      if (state.selected.size) window.REArchiver.openCreateDialog(Array.from(state.selected));
    });
    document.getElementById("btn-open-with").addEventListener("click", () => {
      const p = Array.from(state.selected)[0];
      if (p) invoke("open_with_native", { path: p }).catch((e) => toast(`${e}`, "err"));
    });
    document.getElementById("add-tag-btn")?.addEventListener("click", () => {
      document.getElementById("new-tag-name").value = "";
      document.getElementById("tag-create-modal").classList.remove("hidden", "closing");
      setTimeout(() => document.getElementById("new-tag-name").focus(), 20);
    });
    document.querySelectorAll("#new-tag-colors .color-swatch").forEach((sw) => {
      sw.addEventListener("click", () => {
        state.newTagColor = sw.dataset.color;
        document.querySelectorAll("#new-tag-colors .color-swatch").forEach((x) => x.classList.toggle("active", x === sw));
      });
    });
    document.getElementById("tag-create-cancel")?.addEventListener("click", () => closeModalAnimated("tag-create-modal"));
    document.getElementById("tag-create-ok")?.addEventListener("click", () => {
      const name = document.getElementById("new-tag-name").value.trim();
      if (!name) return;
      state.tags.push({ id: `t_${Date.now()}`, name, color: state.newTagColor, items: [] });
      saveTags(); renderSidebar();
      closeModalAnimated("tag-create-modal");
      toast(`Тэг «${name}» создан`);
    });
    document.getElementById("tag-assign-list")?.addEventListener("click", (ev) => {
      const btn = ev.target.closest("[data-assign-tid]");
      if (!btn) return;
      const tid = btn.dataset.assignTid;
      const on = btn.classList.toggle("active");
      state.tagAssignPaths.forEach((p) => {
        const e = state.entries.find((x) => x.path === p);
        const tag = state.tags.find((x) => x.id === tid);
        if (!tag) return;
        tag.items = tag.items || [];
        const idx = tag.items.findIndex((x) => x.path.toLowerCase() === p.toLowerCase());
        if (on && idx < 0) tag.items.push({ path: p, is_dir: Boolean(e?.is_dir), name: tabTitleForPath(p) });
        if (!on && idx >= 0) tag.items.splice(idx, 1);
      });
      saveTags(); renderSidebar(); renderEntries();
    });
    document.getElementById("tag-assign-close")?.addEventListener("click", () => closeModalAnimated("tag-assign-modal"));
    document.getElementById("btn-hidden").addEventListener("click", (ev) => {
      state.showHidden = !state.showHidden;
      ev.currentTarget.classList.toggle("active", state.showHidden);
      if (activeTab().path !== "HOME") navigate(activeTab().path, false);
      if (state.dualPane && state.rightPath !== "HOME") renderRightPane();
    });
    document.getElementById("btn-preview").addEventListener("click", () => {
      state.showPreview = !state.showPreview;
      syncPreviewVisibility();
      if (state.showPreview && state.selected.size === 1) updatePreview(Array.from(state.selected)[0]);
    });
    document.getElementById("preview-quicklook-btn").addEventListener("click", () => {
      const p = Array.from(state.selected)[0];
      if (p) openQuickLook(p);
    });
    document.getElementById("btn-dual").addEventListener("click", () => {
      state.dualPane = !state.dualPane;
      document.getElementById("pane-right").classList.toggle("hidden", !state.dualPane);
      document.getElementById("pane-splitter").classList.toggle("hidden", !state.dualPane);
      document.getElementById("pane-left-head").classList.toggle("hidden", !state.dualPane);
      updateToolbar();
      syncPreviewVisibility();
      if (state.dualPane) renderRightPane();
    });
    document.getElementById("pane-right-home").addEventListener("click", () => { state.rightPath = "HOME"; renderRightPane(); });
    document.getElementById("pane-right-up").addEventListener("click", () => {
      if (state.rightPath === "HOME") return;
      const c = state.rightPath.replace(/[\\/]+$/, "");
      const idx = Math.max(c.lastIndexOf("\\"), c.lastIndexOf("/"));
      state.rightPath = idx <= 2 ? "HOME" : c.slice(0, idx);
      renderRightPane();
    });
    document.getElementById("btn-terminal").addEventListener("click", () => {
      if (activeTab().path !== "HOME") invoke("open_in_terminal", { dir: activeTab().path });
    });

    document.querySelectorAll(".view-btn").forEach((b) =>
      b.addEventListener("click", () => {
        if (state.viewMode === b.dataset.view) return;
        state.viewMode = b.dataset.view;
        document.querySelectorAll(".view-btn").forEach((x) => x.classList.toggle("active", x === b));
        renderEntries(); playViewMorph();
      })
    );

    // Floating Selection Dock
    document.getElementById("selection-dock").addEventListener("click", (ev) => {
      const btn = ev.target.closest("button[data-dock]");
      if (!btn || btn.disabled) return;
      const act = btn.dataset.dock;
      const p = Array.from(state.selected)[0];
      if (act === "clear") { state.selected.clear(); syncSelectionClasses(); }
      else if (act === "open") {
        const e = state.entries.find((x) => x.path === p);
        if (e) openItemSmart(p, e.is_dir);
      } else if (act === "openwith") { if (p) invoke("open_with_native", { path: p }); }
      else if (act === "tag") { if (state.selected.size) openTagAssignModal(Array.from(state.selected)); }
      else if (act === "zip") { if (state.selected.size) window.REArchiver.openCreateDialog(Array.from(state.selected)); }
      else if (act === "compare") {
        const arr = Array.from(state.selected);
        if (arr.length === 2) openCompareModal(arr[0], arr[1]);
        else toast("Выберите ровно 2 файла для сравнения", "err");
      }
      else if (act === "quicklook") { if (p) openQuickLook(p); }
      else if (act === "copy") document.getElementById("btn-copy").click();
      else if (act === "cut") document.getElementById("btn-cut").click();
      else if (act === "rename") document.getElementById("btn-rename").click();
      else if (act === "props") document.getElementById("btn-props").click();
      else if (act === "delete") doDelete(false);
    });

    // Primary Pane: pointer drag start, click selection, dblclick open, middle-click tab, context menu
    const vc = document.getElementById("view-container");
    vc.addEventListener("pointerdown", (ev) => {
      if (ev.button === 1) {
        const row = ev.target.closest("[data-path][data-dir='true']");
        if (row) { ev.preventDefault(); createTab(row.dataset.path); }
        return;
      }
      if (ev.button !== 0) return;
      const row = ev.target.closest("[data-path]");
      if (!row) return;
      const p = row.dataset.path;
      const paths = state.selected.has(p) ? Array.from(state.selected) : [p];
      state.fileDrag = { paths, set: new Set(paths), sx: ev.clientX, sy: ev.clientY, active: false, drop: null, hoverTabId: null, hoverTimer: null };
    });

    vc.addEventListener("click", (ev) => {
      const sortTh = ev.target.closest("th[data-sort]");
      if (sortTh) {
        const key = sortTh.dataset.sort;
        if (state.sort.key === key) state.sort.dir = state.sort.dir === "asc" ? "desc" : "asc";
        else { state.sort.key = key; state.sort.dir = key === "modified_unix" || key === "size_bytes" ? "desc" : "asc"; }
        renderEntries();
        return;
      }
      const row = ev.target.closest("[data-path]");
      if (!row) return;
      const p = row.dataset.path;
      const list = getVisibleEntries();
      const idx = list.findIndex((e) => e.path === p);
      if (ev.ctrlKey) {
        if (state.selected.has(p)) state.selected.delete(p); else state.selected.add(p);
      } else if (ev.shiftKey && state.lastSelectedIdx >= 0 && idx >= 0) {
        const [a, b] = [Math.min(state.lastSelectedIdx, idx), Math.max(state.lastSelectedIdx, idx)];
        state.selected.clear();
        for (let i = a; i <= b; i++) state.selected.add(list[i].path);
      } else {
        state.selected.clear();
        state.selected.add(p);
      }
      state.lastSelectedIdx = idx;
      syncSelectionClasses();
      if (state.selected.size === 1) updatePreview(p);
    });

    // LMB empty-space click deselects items; drag >= 6px triggers rubber-band marquee selection
    const paneLeft = document.getElementById("pane-left");
    const marqueeEl = document.getElementById("marquee-box");
    paneLeft.addEventListener("pointerdown", (ev) => {
      if (ev.button !== 0 || activeTab().path === "HOME" || activeTab().path === "GALLERY") return;
      if (ev.target.closest("[data-path], th, button, input, .quick-card, .drive-card, .tag-item-card, .gallery-card, .gallery-hero")) return;
      const paneRect = paneLeft.getBoundingClientRect();
      const sx = ev.clientX;
      const sy = ev.clientY;
      let started = false;
      const onMove = (m) => {
        const dx = Math.abs(m.clientX - sx);
        const dy = Math.abs(m.clientY - sy);
        if (!started && dx < 6 && dy < 6) return;
        started = true;
        const x1 = Math.min(sx, m.clientX);
        const y1 = Math.min(sy, m.clientY);
        const x2 = Math.max(sx, m.clientX);
        const y2 = Math.max(sy, m.clientY);
        marqueeEl.classList.remove("hidden");
        marqueeEl.style.left = `${x1 - paneRect.left + paneLeft.scrollLeft}px`;
        marqueeEl.style.top = `${y1 - paneRect.top + paneLeft.scrollTop}px`;
        marqueeEl.style.width = `${x2 - x1}px`;
        marqueeEl.style.height = `${y2 - y1}px`;
        if (!m.ctrlKey) state.selected.clear();
        document.querySelectorAll("#view-container [data-path]").forEach((el) => {
          const r = el.getBoundingClientRect();
          const hit = r.right >= x1 && r.left <= x2 && r.bottom >= y1 && r.top <= y2;
          if (hit) state.selected.add(el.dataset.path);
        });
        syncSelectionClasses();
      };
      const onUp = () => {
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onUp);
        marqueeEl.classList.add("hidden");
        if (started) {
          state.justDragged = true;
          setTimeout(() => { state.justDragged = false; }, 120);
        }
      };
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
    });

    paneLeft.addEventListener("click", (ev) => {
      if (state.justDragged) return;
      if (ev.target.closest("[data-path], th, button, input, .quick-card, .drive-card, .tag-item-card, .gallery-card, .gallery-hero")) return;
      if (state.selected.size > 0) {
        state.selected.clear();
        syncSelectionClasses();
        clearPreview();
      }
    });

    vc.addEventListener("dblclick", (ev) => {
      const row = ev.target.closest("[data-path]");
      if (!row) return;
      openItemSmart(row.dataset.path, row.dataset.dir === "true");
    });

    // Right Pane drag source + dblclick open
    const rvc = document.getElementById("view-container-right");
    rvc.addEventListener("pointerdown", (ev) => {
      if (ev.button !== 0) return;
      const row = ev.target.closest("[data-rpath]");
      if (!row) return;
      const p = row.dataset.rpath;
      state.fileDrag = { paths: [p], set: new Set([p]), sx: ev.clientX, sy: ev.clientY, active: false, drop: null, hoverTabId: null, hoverTimer: null };
    });
    rvc.addEventListener("dblclick", (ev) => {
      const row = ev.target.closest("[data-rpath]");
      if (!row) return;
      if (row.dataset.dir === "true") { state.rightPath = row.dataset.rpath; renderRightPane(); }
      else invoke("open_item", { path: row.dataset.rpath }).catch((e) => toast(`${e}`, "err"));
    });

    // File Context Menu
    vc.addEventListener("contextmenu", (ev) => {
      const row = ev.target.closest("[data-path]");
      if (!row) return;
      ev.preventDefault();
      const p = row.dataset.path;
      if (!state.selected.has(p)) {
        state.selected.clear(); state.selected.add(p); syncSelectionClasses();
      }
      state.ctxPath = p;
      const menu = document.getElementById("ctx-menu");
      menu.classList.remove("hidden");
      const r = menu.getBoundingClientRect();
      menu.style.left = `${Math.min(ev.clientX, window.innerWidth - r.width - 8)}px`;
      menu.style.top = `${Math.min(ev.clientY, window.innerHeight - r.height - 8)}px`;
    });

    document.getElementById("ctx-menu").addEventListener("click", (ev) => {
      const btn = ev.target.closest("button");
      const p = state.ctxPath;
      document.getElementById("ctx-menu").classList.add("hidden");
      if (!btn || !p) return;
      const e = state.entries.find((x) => x.path === p);
      switch (btn.dataset.act) {
        case "open": openItemSmart(p, Boolean(e?.is_dir)); break;
        case "ow-notepad": invoke("open_with_app", { path: p, app: "notepad" }); break;
        case "ow-vscode": invoke("open_with_app", { path: p, app: "vscode" }); break;
        case "ow-explorer": invoke("open_with_app", { path: p, app: "explorer" }); break;
        case "ow-native": invoke("open_with_native", { path: p }); break;
        case "tags": openTagAssignModal(Array.from(state.selected)); break;
        case "zip": window.REArchiver.openCreateDialog(Array.from(state.selected)); break;
        case "compare": {
          const arr = Array.from(state.selected);
          if (arr.length === 2) openCompareModal(arr[0], arr[1]);
          else toast("Выберите ровно 2 файла для сравнения", "err");
          break;
        }
        case "quicklook": openQuickLook(p); break;
        case "open-tab": e?.is_dir ? createTab(p) : invoke("open_item", { path: p }); break;
        case "pin-folder":
          if (e?.is_dir) {
            if (!state.pinned.includes(p)) state.pinned.push(p);
            saveJson("re_pinned", state.pinned); renderSidebar();
            toast("Закреплено в быстром доступе");
          } else toast("Закреплять можно только папки", "err");
          break;
        case "cut": document.getElementById("btn-cut").click(); break;
        case "copy": document.getElementById("btn-copy").click(); break;
        case "duplicate":
          invoke("duplicate_item", { path: p }).then(() => { toast("Дубликат создан"); navigate(activeTab().path, false); }).catch((err) => toast(`${err}`, "err"));
          break;
        case "copy-path": copyStr(p, "Путь скопирован"); break;
        case "copy-path-slash": copyStr(p.replace(/\\/g, "/"), "Путь (/) скопирован"); break;
        case "copy-uri": copyStr(`file:///${p.replace(/\\/g, "/")}`, "URI скопирован"); break;
        case "rename": document.getElementById("btn-rename").click(); break;
        case "delete": doDelete(false); break;
        case "delete-perm": doDelete(true); break;
        case "terminal": invoke("open_in_terminal", { dir: e?.is_dir ? p : activeTab().path }); break;
        case "props": openPropertiesModal(p); break;
        case "win-props": invoke("open_native_properties", { path: p }); break;
      }
    });

    // Modals
    document.getElementById("prompt-cancel").addEventListener("click", () => { closeModalAnimated("prompt-modal"); state.promptCb = null; });
    document.getElementById("prompt-ok").addEventListener("click", () => {
      const val = document.getElementById("prompt-input").value.trim();
      const cb = state.promptCb;
      closeModalAnimated("prompt-modal"); state.promptCb = null;
      if (cb && val) cb(val);
    });
    document.getElementById("prompt-input").addEventListener("keydown", (ev) => {
      if (ev.key === "Enter") document.getElementById("prompt-ok").click();
      if (ev.key === "Escape") document.getElementById("prompt-cancel").click();
    });

    ["br-find", "br-replace", "br-prefix", "br-suffix", "br-num-on", "br-num-start"].forEach((id) => {
      document.getElementById(id).addEventListener("input", computeBatchPreview);
      document.getElementById(id).addEventListener("change", computeBatchPreview);
    });
    document.getElementById("batch-close").addEventListener("click", () => closeModalAnimated("batch-modal"));
    document.getElementById("batch-cancel").addEventListener("click", () => closeModalAnimated("batch-modal"));
    document.getElementById("batch-ok").addEventListener("click", async () => {
      const paths = Array.from(state.selected);
      try {
        const records = await invoke("batch_rename", {
          paths,
          find: document.getElementById("br-find").value,
          replace: document.getElementById("br-replace").value,
          prefix: document.getElementById("br-prefix").value,
          suffix: document.getElementById("br-suffix").value,
          startNum: document.getElementById("br-num-on").checked ? (parseInt(document.getElementById("br-num-start").value || "1", 10) || 1) : null,
        });
        if (records.length) state.undoStack.push(records.map((r) => ({ from: r.to, to: r.from })));
        closeModalAnimated("batch-modal");
        toast(`Переименовано: ${records.length}`);
        navigate(activeTab().path, false);
      } catch (err) { toast(`${err}`, "err"); }
    });

    document.getElementById("ql-close").addEventListener("click", () => closeModalAnimated("quicklook-modal"));
    document.getElementById("ql-open-btn").addEventListener("click", () => {
      if (state.qlPath) invoke("open_item", { path: state.qlPath });
    });
    document.getElementById("ql-copy-btn").addEventListener("click", () => {
      if (state.qlText) copyStr(state.qlText, "Текст скопирован");
    });

    // Command Palette
    const palInput = document.getElementById("palette-input");
    palInput.addEventListener("input", () => { state.paletteIdx = 0; renderPaletteList(); });
    palInput.addEventListener("keydown", (ev) => {
      if (ev.key === "Escape") { closeModalAnimated("palette-modal"); }
      else if (ev.key === "ArrowDown") { ev.preventDefault(); state.paletteIdx = Math.min(state.paletteItems.length - 1, state.paletteIdx + 1); renderPaletteList(); }
      else if (ev.key === "ArrowUp") { ev.preventDefault(); state.paletteIdx = Math.max(0, state.paletteIdx - 1); renderPaletteList(); }
      else if (ev.key === "Enter") {
        const it = state.paletteItems[state.paletteIdx];
        closeModalAnimated("palette-modal");
        if (it) it.run();
      }
    });
    document.getElementById("palette-list").addEventListener("click", (ev) => {
      const btn = ev.target.closest("[data-pidx]");
      if (!btn) return;
      const it = state.paletteItems[Number(btn.dataset.pidx)];
      closeModalAnimated("palette-modal");
      if (it) it.run();
    });

    // Backdrop clicks
    ["props-modal", "prompt-modal", "batch-modal", "quicklook-modal", "palette-modal", "zip-create-modal", "zip-view-modal", "tag-create-modal", "tag-assign-modal", "hotkeys-modal", "tools-modal", "compare-modal", "themes-modal"].forEach((id) => {
      document.getElementById(id)?.addEventListener("click", (ev) => {
        if (ev.target.id === id) closeModalAnimated(id);
      });
    });
    document.getElementById("hotkeys-close")?.addEventListener("click", () => closeModalAnimated("hotkeys-modal"));
    document.getElementById("hotkeys-ok")?.addEventListener("click", () => closeModalAnimated("hotkeys-modal"));

    document.addEventListener("click", () => {
      document.getElementById("ctx-menu").classList.add("hidden");
      document.getElementById("tab-ctx-menu").classList.add("hidden");
      createMenu.classList.add("hidden");
      prefsMenu.classList.add("hidden");
    });

    // Hotkeys
    window.addEventListener("keydown", (ev) => {
      const inInput = ev.target.tagName === "INPUT" || ev.target.tagName === "TEXTAREA";
      if (ev.ctrlKey && (ev.key.toLowerCase() === "k" || ev.key.toLowerCase() === "p")) {
        ev.preventDefault(); openPalette(); return;
      }
      if (ev.ctrlKey && ev.key.toLowerCase() === "f") {
        ev.preventDefault(); document.getElementById("search-input").focus(); document.getElementById("search-input").select(); return;
      }
      if (ev.altKey && ev.key.toLowerCase() === "d") {
        ev.preventDefault(); openAddrEdit(); return;
      }
      if (ev.key === "F11") {
        ev.preventDefault(); document.body.classList.toggle("focus-mode"); return;
      }
      if (ev.key === "F1") {
        ev.preventDefault(); document.getElementById("hotkeys-modal").classList.remove("hidden", "closing"); return;
      }
      if (ev.ctrlKey && ev.key === "Tab") {
        ev.preventDefault();
        const idx = state.tabs.findIndex((t) => t.id === state.activeTabId);
        const next = (idx + (ev.shiftKey ? -1 : 1) + state.tabs.length) % state.tabs.length;
        state.activeTabId = state.tabs[next].id; navigate(activeTab().path, false); return;
      }
      if (ev.ctrlKey && !ev.shiftKey && !ev.altKey && /^[1-9]$/.test(ev.key) && !inInput) {
        const target = state.tabs[Number(ev.key) - 1];
        if (target) { ev.preventDefault(); state.activeTabId = target.id; navigate(activeTab().path, false); return; }
      }
      if (inInput) return;
      if (ev.ctrlKey && ev.key === "\\") {
        const m = activeTab().path.match(/^[A-Za-z]:\\/);
        if (m) { ev.preventDefault(); navigate(m[0], true); return; }
      }
      if (ev.key === "Escape") {
        document.getElementById("ctx-menu").classList.add("hidden");
        document.getElementById("tab-ctx-menu").classList.add("hidden");
        ["props-modal", "prompt-modal", "batch-modal", "quicklook-modal", "palette-modal", "zip-create-modal", "zip-view-modal", "tag-create-modal", "tag-assign-modal", "hotkeys-modal", "tools-modal", "compare-modal", "themes-modal"].forEach(closeModalAnimated);
        if (state.selected.size > 0) { state.selected.clear(); syncSelectionClasses(); }
      } else if (ev.key === "F5") {
        ev.preventDefault(); refreshSidebarData(); navigate(activeTab().path, false);
      } else if (ev.key === "F3") {
        ev.preventDefault(); document.getElementById("btn-dual").click();
      } else if (ev.key === " " && state.selected.size === 1 && activeTab().path !== "HOME") {
        ev.preventDefault(); openQuickLook(Array.from(state.selected)[0]);
      } else if (ev.key === "Enter" && state.selected.size === 1 && activeTab().path !== "HOME") {
        const p = Array.from(state.selected)[0];
        const entry = state.entries.find((e) => e.path === p);
        if (entry) {
          ev.preventDefault();
          if (entry.is_dir) navigate(entry.path, true);
          else invoke("open_item", { path: entry.path }).catch((e) => toast(`${e}`, "err"));
        }
      } else if (ev.key === "Backspace") {
        ev.preventDefault(); document.getElementById("btn-up").click();
      } else if (ev.key === "F2" && state.selected.size >= 1) {
        document.getElementById("btn-rename").click();
      } else if (ev.key === "Delete" && state.selected.size > 0) {
        doDelete(ev.shiftKey);
      } else if (ev.ctrlKey && ev.key.toLowerCase() === "l") {
        ev.preventDefault(); openAddrEdit();
      } else if (ev.ctrlKey && ev.shiftKey && ev.key.toLowerCase() === "t") {
        ev.preventDefault();
        const last = state.closedTabs.pop();
        if (last) createTab(last);
      } else if (ev.ctrlKey && ev.key.toLowerCase() === "t") {
        ev.preventDefault(); createTab("HOME");
      } else if (ev.ctrlKey && ev.key.toLowerCase() === "w") {
        ev.preventDefault(); closeTab(state.activeTabId);
      } else if (ev.ctrlKey && ev.key.toLowerCase() === "z") {
        ev.preventDefault(); doUndo();
      } else if (ev.ctrlKey && ev.key.toLowerCase() === "d" && state.selected.size === 1) {
        ev.preventDefault();
        const p = Array.from(state.selected)[0];
        invoke("duplicate_item", { path: p }).then(() => { toast("Дубликат создан"); navigate(activeTab().path, false); }).catch((err) => toast(`${err}`, "err"));
      } else if (ev.ctrlKey && ev.key.toLowerCase() === "i" && activeTab().path !== "HOME") {
        ev.preventDefault();
        const next = new Set();
        getVisibleEntries().forEach((e) => { if (!state.selected.has(e.path)) next.add(e.path); });
        state.selected = next; syncSelectionClasses();
      } else if (ev.ctrlKey && ev.key.toLowerCase() === "c" && state.selected.size) {
        document.getElementById("btn-copy").click();
      } else if (ev.ctrlKey && ev.key.toLowerCase() === "x" && state.selected.size) {
        document.getElementById("btn-cut").click();
      } else if (ev.ctrlKey && ev.key.toLowerCase() === "v") {
        doPaste();
      } else if (ev.ctrlKey && ev.key.toLowerCase() === "a" && activeTab().path !== "HOME") {
        ev.preventDefault();
        getVisibleEntries().forEach((e) => state.selected.add(e.path));
        syncSelectionClasses();
      }
    });

    bindSplitters();
    window.addEventListener("focus", refreshSidebarData);
    window.addEventListener("resize", updateSidebarPill);

    document.getElementById("btn-tools")?.addEventListener("click", openToolsModal);
    document.getElementById("tools-close")?.addEventListener("click", () => closeModalAnimated("tools-modal"));
    document.getElementById("tools-scan-btn")?.addEventListener("click", runToolsScan);
    document.querySelectorAll("#tools-modal [data-tooltab]").forEach((btn) => {
      btn.addEventListener("click", () => {
        activeToolsTab = btn.dataset.tooltab;
        document.querySelectorAll("#tools-modal [data-tooltab]").forEach((b) => b.classList.toggle("active", b === btn));
        document.getElementById("tools-summary").textContent = "";
        document.getElementById("tools-body").innerHTML = '<div class="preview-empty">Нажмите «Сканировать текущую папку» для поиска.</div>';
      });
    });
    document.getElementById("tools-body")?.addEventListener("click", async (ev) => {
      const btn = ev.target.closest("button[data-trash-path]");
      if (!btn) return;
      const p = btn.dataset.trashPath;
      try {
        await invoke("delete_items", { paths: [p], permanent: false });
        btn.closest(".dup-item-row")?.remove();
        toast("Перемещено в корзину", "ok");
        navigate(activeTab().path, false);
      } catch (err) { toast(`${err}`, "err"); }
    });
    document.getElementById("compare-close")?.addEventListener("click", () => closeModalAnimated("compare-modal"));
    document.getElementById("open-themes-btn")?.addEventListener("click", openThemesModal);
    document.getElementById("themes-close")?.addEventListener("click", () => closeModalAnimated("themes-modal"));
  }

  let activeToolsTab = "dups";

  function openToolsModal() {
    const dir = activeTab().path;
    document.getElementById("tools-dir-label").textContent = dir === "HOME" || dir === "GALLERY" ? "Выберите конкретную папку или диск" : dir;
    document.getElementById("tools-summary").textContent = "";
    document.getElementById("tools-body").innerHTML = '<div class="preview-empty">Нажмите «Сканировать текущую папку» для поиска.</div>';
    document.getElementById("tools-modal").classList.remove("hidden", "closing");
  }

  async function runToolsScan() {
    const dir = activeTab().path;
    if (!dir || dir === "HOME" || dir === "GALLERY" || dir.startsWith("TAG:")) {
      toast("Откройте обычную папку или диск для сканирования", "err");
      return;
    }
    const body = document.getElementById("tools-body");
    const sumEl = document.getElementById("tools-summary");
    const btn = document.getElementById("tools-scan-btn");
    btn.disabled = true;
    body.innerHTML = '<div class="preview-empty">Сканирование...</div>';
    sumEl.textContent = "";
    try {
      if (activeToolsTab === "dups") {
        const rep = await invoke("find_duplicates", { dir, maxFiles: 5000 });
        sumEl.textContent = `Проверено файлов: ${rep.scanned_files} · Групп дубликатов: ${rep.groups.length} · Можно освободить: ${fmtSize(rep.wasted_bytes)}`;
        if (!rep.groups.length) {
          body.innerHTML = '<div class="preview-empty">Дубликаты не найдены!</div>';
        } else {
          body.innerHTML = rep.groups.map((g) => `<div class="dup-group-card">
            <div class="dup-group-head"><span>${fmtSize(g.size_bytes)} × ${g.paths.length} шт.</span><span class="muted">${esc(g.hash.slice(0, 14))}…</span></div>
            ${g.paths.map((p, idx) => `<div class="dup-item-row">
              <span class="dup-item-path" title="${esc(p)}">${esc(p)}</span>
              ${idx === 0 ? '<span class="meta-badge">Оригинал</span>' : `<button type="button" class="cmd-btn danger" data-trash-path="${esc(p)}">В корзину</button>`}
            </div>`).join("")}
          </div>`).join("");
        }
      } else {
        const empties = await invoke("find_empty_folders", { dir });
        sumEl.textContent = `Найдено пустых папок: ${empties.length}`;
        if (!empties.length) {
          body.innerHTML = '<div class="preview-empty">Пустые папки не найдены!</div>';
        } else {
          body.innerHTML = empties.map((p) => `<div class="dup-item-row">
            <span class="dup-item-path" title="${esc(p)}">${esc(p)}</span>
            <button type="button" class="cmd-btn danger" data-trash-path="${esc(p)}">В корзину</button>
          </div>`).join("");
        }
      }
    } catch (err) {
      body.innerHTML = `<div class="preview-empty">${esc(err)}</div>`;
    } finally {
      btn.disabled = false;
    }
  }

  async function openCompareModal(pathA, pathB) {
    const modal = document.getElementById("compare-modal");
    const body = document.getElementById("compare-body");
    const verdict = document.getElementById("compare-verdict");
    verdict.textContent = "Сравнение...";
    body.innerHTML = '<div class="preview-empty">Чтение и хэширование файлов...</div>';
    modal.classList.remove("hidden", "closing");
    try {
      const r = await invoke("compare_files", { pathA, pathB });
      verdict.innerHTML = r.identical
        ? '<span class="verdict-ok">Файлы полностью идентичны (SHA-256 совпадает)</span>'
        : '<span class="verdict-diff">Файлы различаются</span>';
      const meta = `<div class="cmp-meta-grid">
        <div class="cmp-meta-card"><strong>${esc(tabTitleForPath(r.path_a))}</strong><div class="muted">${fmtSize(r.size_a)} · ${fmtDate(r.mod_a)}</div><div class="mono muted" style="font-size:10px;margin-top:4px">${esc(r.sha256_a.slice(0, 24) || "—")}…</div></div>
        <div class="cmp-meta-card"><strong>${esc(tabTitleForPath(r.path_b))}</strong><div class="muted">${fmtSize(r.size_b)} · ${fmtDate(r.mod_b)}</div><div class="mono muted" style="font-size:10px;margin-top:4px">${esc(r.sha256_b.slice(0, 24) || "—")}…</div></div>
      </div>`;
      if (r.is_text && r.diff_lines.length) {
        body.innerHTML = meta + `<div class="csv-preview-wrap"><table class="cmp-diff-table"><tbody>${r.diff_lines.map((l) => `<tr class="diff-${l.kind}"><td class="cmp-ln">${l.line_num}</td><td>${esc(l.left)}</td><td>${esc(l.right)}</td></tr>`).join("")}</tbody></table></div>`;
      } else {
        body.innerHTML = meta + '<div class="preview-empty">Текстовый diff недоступен (бинарные или слишком большие файлы).</div>';
      }
    } catch (err) {
      body.innerHTML = `<div class="preview-empty">${esc(err)}</div>`;
    }
  }

  async function init() {
    if (!invoke) return;
    const hostApi = {
      invoke, toast, copyStr, closeModal: closeModalAnimated,
      refresh: () => navigate(activeTab().path, false),
      openProps: (p) => window.REInspector.open(p),
      openZipCreate: (arr) => window.REArchiver.openCreateDialog(arr),
      openWithNative: (p) => invoke("open_with_native", { path: p }).catch((e) => toast(`${e}`, "err")),
      getCachedThumb: (p) => state.thumbCache.get(p) || null,
      fetchThumbs: (list) => fetchThumbnails(list),
      getTags: () => state.tags,
      getTagsForPath,
      toggleTagForPath,
      openTags: (paths) => openTagAssignModal(paths),
    };
    window.REArchiver.init(hostApi);
    window.REMedia.init(hostApi);
    window.REInspector.init(hostApi);
    applyPrefs();
    bindEvents();
    const sharedTheme = await window.RustSuiteThemes?.loadShared(invoke);
    if (sharedTheme && sharedTheme !== prefs.theme) { prefs.theme = sharedTheme; applyPrefs(false); }
    setInterval(async () => {
      const st = await window.RustSuiteThemes?.loadShared(invoke);
      if (st && st !== prefs.theme) { prefs.theme = st; applyPrefs(false); }
    }, 3000);
    state.sidebar = await invoke("get_sidebar_data");
    const saved = loadJson("re_tabs", []);
    if (Array.isArray(saved) && saved.length > 0) {
      state.tabs = saved.slice(0, 12).map((t) => ({
        id: ++tabCounter,
        path: t.path || "HOME",
        title: tabTitleForPath(t.path || "HOME"),
        history: [t.path || "HOME"],
        histIdx: 0,
      }));
      state.activeTabId = state.tabs[0].id;
    }
    renderSidebar();
    const initial = await invoke("get_initial_target").catch(() => null);
    if (initial?.dir) {
      await navigate(initial.dir, false, "fade", initial.select_file || null);
    } else {
      await navigate(activeTab().path || "HOME", false, "fade");
    }
  }

  document.addEventListener("DOMContentLoaded", init);
})();

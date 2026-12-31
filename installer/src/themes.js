window.RustSuiteThemes = (() => {
  "use strict";

  const LIST = [
    // Liquid Glass (4)
    { id: "liquid-glass", name: "Liquid Glass", group: "Liquid Glass", isGlass: true, isLight: false, previewBg: "linear-gradient(135deg,#0ea5e9,#6366f1 55%,#14b8a6)", previewCard: "rgba(255,255,255,0.22)", previewAccent: "#67e8f9", badge: "GLASS" },
    { id: "liquid-dark", name: "Liquid Dark", group: "Liquid Glass", isGlass: true, isLight: false, previewBg: "linear-gradient(135deg,#04070f,#1e3a8a 60%,#312e81)", previewCard: "rgba(255,255,255,0.12)", previewAccent: "#60a5fa", badge: "GLASS" },
    { id: "liquid-aurora", name: "Liquid Aurora", group: "Liquid Glass", isGlass: true, isLight: false, previewBg: "linear-gradient(135deg,#059669,#7c3aed 52%,#0d9488)", previewCard: "rgba(255,255,255,0.18)", previewAccent: "#34d399", badge: "GLASS" },
    { id: "crystal-light", name: "Crystal Glass Light", group: "Liquid Glass", isGlass: true, isLight: true, previewBg: "linear-gradient(135deg,#bae6fd,#f8fafc 50%,#ddd6fe)", previewCard: "rgba(255,255,255,0.72)", previewAccent: "#0284c7", badge: "GLASS" },

    // Классика и Светлые (4)
    { id: "matte-dark", name: "Матовая тёмная", group: "Классика и светлые", isGlass: false, isLight: false, previewBg: "#111114", previewCard: "#1a1a1f", previewAccent: "#60cdff" },
    { id: "obsidian", name: "Обсидиан", group: "Классика и светлые", isGlass: false, isLight: false, previewBg: "#11131a", previewCard: "#1a1e2b", previewAccent: "#56ccf2" },
    { id: "oled", name: "OLED Чёрная", group: "Классика и светлые", isGlass: false, isLight: false, previewBg: "#000000", previewCard: "#0f0f14", previewAccent: "#38bdf8" },
    { id: "fluent-light", name: "Светлая Fluent", group: "Классика и светлые", isGlass: false, isLight: true, previewBg: "#f3f5f9", previewCard: "#ffffff", previewAccent: "#0284c7" },

    // Палитры разработчиков (6)
    { id: "nord", name: "Nordic Frost", group: "Палитры разработчиков", isGlass: false, isLight: false, previewBg: "#2e3440", previewCard: "#3b4252", previewAccent: "#88c0d0" },
    { id: "tokyo-night", name: "Tokyo Night", group: "Палитры разработчиков", isGlass: false, isLight: false, previewBg: "#1a1b26", previewCard: "#24283b", previewAccent: "#7aa2f7" },
    { id: "catppuccin", name: "Catppuccin Mocha", group: "Палитры разработчиков", isGlass: false, isLight: false, previewBg: "#1e1e2e", previewCard: "#313244", previewAccent: "#cba6f7" },
    { id: "dracula", name: "Dracula", group: "Палитры разработчиков", isGlass: false, isLight: false, previewBg: "#282a36", previewCard: "#3b3e52", previewAccent: "#ff79c6" },
    { id: "gruvbox", name: "Gruvbox Warm", group: "Палитры разработчиков", isGlass: false, isLight: false, previewBg: "#282828", previewCard: "#3c3836", previewAccent: "#fabd2f" },
    { id: "solarized-dark", name: "Solarized Deep", group: "Палитры разработчиков", isGlass: false, isLight: false, previewBg: "#002b36", previewCard: "#073642", previewAccent: "#2aa198" },

    // Яркие и Атмосферные (8)
    { id: "cyberpunk", name: "Cyberpunk 2077", group: "Яркие и атмосферные", isGlass: false, isLight: false, previewBg: "linear-gradient(135deg,#0e0e18,#261233)", previewCard: "#181829", previewAccent: "#fcee0a" },
    { id: "synthwave", name: "Synthwave 84", group: "Яркие и атмосферные", isGlass: false, isLight: false, previewBg: "linear-gradient(135deg,#211638,#4b1d5a)", previewCard: "#2a1d47", previewAccent: "#ff7edb" },
    { id: "emerald-forest", name: "Изумрудный лес", group: "Яркие и атмосферные", isGlass: false, isLight: false, previewBg: "#0c1f1a", previewCard: "#122b24", previewAccent: "#10b981" },
    { id: "crimson-noir", name: "Crimson Noir", group: "Яркие и атмосферные", isGlass: false, isLight: false, previewBg: "#190d11", previewCard: "#241319", previewAccent: "#fb7185" },
    { id: "royal-gold", name: "Royal Gold", group: "Яркие и атмосферные", isGlass: false, isLight: false, previewBg: "#17140d", previewCard: "#221d13", previewAccent: "#f5c542" },
    { id: "ocean-deep", name: "Глубокий океан", group: "Яркие и атмосферные", isGlass: false, isLight: false, previewBg: "#091b30", previewCard: "#0f2640", previewAccent: "#38bdf8" },
    { id: "sakura", name: "Сакура", group: "Яркие и атмосферные", isGlass: false, isLight: false, previewBg: "#261928", previewCard: "#332236", previewAccent: "#f9a8d4" },
    { id: "monochrome", name: "Монохром Pro", group: "Яркие и атмосферные", isGlass: false, isLight: false, previewBg: "#121212", previewCard: "#1f1f1f", previewAccent: "#e5e5e5" },
  ];

  const LEGACY_MAP = {
    matte: "matte-dark",
    light: "fluent-light",
    slate: "nord",
  };

  function resolveId(raw) {
    const id = LEGACY_MAP[raw] || raw;
    return LIST.some((t) => t.id === id) ? id : "liquid-glass";
  }

  function find(id) {
    const rid = resolveId(id);
    return LIST.find((t) => t.id === rid) || LIST[0];
  }

  function apply(themeId) {
    const t = find(themeId);
    const body = document.body;
    if (!body) return t;
    // Clean old theme-* classes that might clash
    body.classList.remove("theme-matte", "theme-oled", "theme-light", "theme-obsidian", "theme-slate", "is-glass", "is-light");
    body.dataset.theme = t.id;
    if (t.isGlass) body.classList.add("is-glass");
    if (t.isLight) body.classList.add("is-light");
    return t;
  }

  function renderGallery(container, currentId, onPick) {
    if (!container) return;
    const activeId = resolveId(currentId);
    const groups = [];
    const byGroup = new Map();
    for (const t of LIST) {
      if (!byGroup.has(t.group)) {
        byGroup.set(t.group, []);
        groups.push(t.group);
      }
      byGroup.get(t.group).push(t);
    }

    container.innerHTML = `<div class="theme-gallery-groups">${groups.map((g) => `
      <div>
        <div class="theme-group-title">${g} <span>(${byGroup.get(g).length})</span></div>
        <div class="theme-group-grid">
          ${byGroup.get(g).map((t) => `
            <button type="button" class="theme-card-btn ${t.id === activeId ? "active" : ""}" data-pick-theme="${t.id}">
              <div class="theme-swatch-preview" style="background:${t.previewBg}">
                <span class="sw-dot" style="background:${t.previewAccent}"></span>
                <span class="sw-pill" style="background:${t.previewCard}"></span>
                <span class="sw-bar" style="background:${t.previewCard}"></span>
                ${t.isGlass ? '<span class="sw-glass-sheen"></span>' : ""}
              </div>
              <div class="theme-card-meta">
                <span>${t.name}</span>
                ${t.badge ? `<span class="theme-card-badge">${t.badge}</span>` : ""}
              </div>
            </button>
          `).join("")}
        </div>
      </div>
    `).join("")}</div>`;

    container.querySelectorAll("button[data-pick-theme]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const id = btn.dataset.pickTheme;
        container.querySelectorAll("button[data-pick-theme]").forEach((b) => b.classList.toggle("active", b === btn));
        if (onPick) onPick(id);
      });
    });
  }

  async function loadShared(invoke) {
    if (!invoke) return null;
    try {
      const id = await invoke("get_shared_theme");
      return id ? resolveId(id) : null;
    } catch {
      return null;
    }
  }

  async function saveShared(invoke, themeId) {
    if (!invoke) return;
    try {
      await invoke("set_shared_theme", { theme: resolveId(themeId) });
    } catch {}
  }

  return { LIST, resolveId, find, apply, renderGallery, loadShared, saveShared };
})();

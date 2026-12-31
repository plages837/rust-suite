window.REArchiver = (() => {
  "use strict";

  let api = null;
  let createSources = [];
  let createLevel = 6;
  let activeArchive = null;
  let archiveFilter = "";
  let sortState = { key: "name", dir: "asc" };

  function esc(v) {
    return String(v ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }
  function fmtSize(b) {
    if (b >= 1024 ** 3) return `${(b / 1024 ** 3).toFixed(2)} ГБ`;
    if (b >= 1024 ** 2) return `${(b / 1024 ** 2).toFixed(1)} МБ`;
    if (b >= 1024) return `${(b / 1024).toFixed(0)} КБ`;
    return `${b} Б`;
  }
  function baseName(p) {
    return String(p || "").replace(/[\\/]+$/, "").split(/[\\/]/).pop() || "archive";
  }
  function parentDir(p) {
    const c = String(p || "").replace(/[\\/]+$/, "");
    const idx = Math.max(c.lastIndexOf("\\"), c.lastIndexOf("/"));
    return idx > 2 ? c.slice(0, idx) : c;
  }

  function init(hostApi) {
    api = hostApi;

    document.getElementById("zip-create-close")?.addEventListener("click", () => api.closeModal("zip-create-modal"));
    document.getElementById("zip-create-cancel")?.addEventListener("click", () => api.closeModal("zip-create-modal"));
    document.querySelectorAll("#zip-levels .filter-chip").forEach((btn) => {
      btn.addEventListener("click", () => {
        createLevel = Number(btn.dataset.level);
        document.querySelectorAll("#zip-levels .filter-chip").forEach((b) => b.classList.toggle("active", b === btn));
      });
    });
    document.getElementById("zip-create-ok")?.addEventListener("click", async () => {
      const rawName = document.getElementById("zip-create-name").value.trim();
      if (!rawName || !createSources.length) return;
      const addDate = Boolean(document.getElementById("zip-add-date")?.checked);
      const eachItem = Boolean(document.getElementById("zip-each-item")?.checked);
      const dateSuffix = addDate ? `_${new Date().toISOString().slice(0, 10)}` : "";
      const btn = document.getElementById("zip-create-ok");
      btn.disabled = true; btn.textContent = "Сжатие...";
      try {
        if (eachItem && createSources.length > 1) {
          let ok = 0;
          for (const src of createSources) {
            const stem = baseName(src).replace(/\.[^.]+$/, "");
            const destZip = `${parentDir(src)}\\${stem}${dateSuffix}.zip`;
            await api.invoke("zip_create", { sources: [src], destZip, level: createLevel });
            ok++;
          }
          api.closeModal("zip-create-modal");
          api.toast(`Создано отдельных архивов: ${ok}`, "ok", 4500);
        } else {
          const cleanStem = rawName.replace(/\.zip$/i, "");
          const name = `${cleanStem}${dateSuffix}.zip`;
          const destZip = `${parentDir(createSources[0])}\\${name}`;
          const res = await api.invoke("zip_create", { sources: createSources, destZip, level: createLevel });
          api.closeModal("zip-create-modal");
          api.toast(`Архив создан: ${name} (${res.files_added} ф., ${fmtSize(res.archive_bytes)})`, "ok", 4500);
        }
        api.refresh();
      } catch (err) {
        api.toast(`${err}`, "err", 5000);
      } finally {
        btn.disabled = false; btn.textContent = "Создать архив";
      }
    });

    document.getElementById("zip-view-close")?.addEventListener("click", () => api.closeModal("zip-view-modal"));
    document.getElementById("zip-view-search")?.addEventListener("input", (ev) => {
      archiveFilter = ev.target.value;
      renderArchiveEntries();
    });
    document.getElementById("zip-sel-all")?.addEventListener("change", (ev) => {
      const on = ev.target.checked;
      document.querySelectorAll("#zip-view-tbody .zip-chk").forEach((c) => { c.checked = on; });
    });
    document.querySelectorAll("#zip-view-modal th[data-zsort]").forEach((th) => {
      th.addEventListener("click", () => {
        const key = th.dataset.zsort;
        if (sortState.key === key) sortState.dir = sortState.dir === "asc" ? "desc" : "asc";
        else { sortState.key = key; sortState.dir = key === "name" ? "asc" : "desc"; }
        document.querySelectorAll("#zip-view-modal th[data-zsort]").forEach((h) => {
          h.classList.remove("sorted-asc", "sorted-desc");
          const ind = h.querySelector(".sort-indicator");
          if (ind) ind.textContent = "";
          if (h.dataset.zsort === sortState.key) {
            h.classList.add(sortState.dir === "asc" ? "sorted-asc" : "sorted-desc");
            if (ind) ind.textContent = sortState.dir === "asc" ? "▲" : "▼";
          }
        });
        renderArchiveEntries();
      });
    });
    document.getElementById("zip-verify-btn")?.addEventListener("click", async () => {
      if (!activeArchive?.path) return;
      if (isTarPath(activeArchive.path)) {
        api.toast("Проверка CRC32 поддерживается для архивов ZIP", "err");
        return;
      }
      try {
        const res = await api.invoke("zip_verify", { archivePath: activeArchive.path });
        if (res.all_ok) {
          api.toast(`CRC32 ОК: проверено записей ${res.ok_entries} / ${res.total_entries}`, "ok", 4500);
        } else {
          api.toast(`Ошибки целостности (${res.failed_entries.length}): ${res.failed_entries.slice(0, 2).join(", ")}`, "err", 7000);
        }
      } catch (err) {
        api.toast(`${err}`, "err", 5000);
      }
    });
    document.getElementById("zip-ext-here")?.addEventListener("click", () => extractArchive(false, false));
    document.getElementById("zip-ext-sub")?.addEventListener("click", () => extractArchive(true, false));
    document.getElementById("zip-ext-sel")?.addEventListener("click", () => extractArchive(false, true));
    document.getElementById("zip-ext-win")?.addEventListener("click", () => {
      if (activeArchive?.path) api.invoke("open_item", { path: activeArchive.path });
    });
  }

  function openCreateDialog(sources) {
    if (!sources || !sources.length) return;
    createSources = sources.slice();
    createLevel = 6;
    document.querySelectorAll("#zip-levels .filter-chip").forEach((b) => b.classList.toggle("active", b.dataset.level === "6"));
    const stem = sources.length === 1 ? baseName(sources[0]).replace(/\.[^.]+$/, "") : "Архив";
    document.getElementById("zip-create-name").value = `${stem}.zip`;
    document.getElementById("zip-create-list").innerHTML = sources
      .slice(0, 8)
      .map((s) => `<div class="zip-src-item">${esc(baseName(s))}</div>`)
      .join("") + (sources.length > 8 ? `<div class="muted">... и ещё ${sources.length - 8}</div>` : "");
    document.getElementById("zip-create-modal").classList.remove("hidden", "closing");
    setTimeout(() => {
      const inp = document.getElementById("zip-create-name");
      inp.focus(); inp.select();
    }, 30);
  }

  function isTarPath(p) {
    const low = String(p || "").toLowerCase();
    return low.endsWith(".tar") || low.endsWith(".tar.gz") || low.endsWith(".tgz");
  }

  async function openArchive(path) {
    archiveFilter = "";
    sortState = { key: "name", dir: "asc" };
    document.getElementById("zip-sel-all").checked = false;
    document.getElementById("zip-view-search").value = "";
    document.getElementById("zip-view-title").textContent = baseName(path);
    document.getElementById("zip-view-meta").textContent = "Чтение структуры архива...";
    document.getElementById("zip-view-tbody").innerHTML = '<tr><td colspan="5" class="empty-state">Загрузка...</td></tr>';
    document.getElementById("zip-view-modal").classList.remove("hidden", "closing");
    try {
      const cmd = isTarPath(path) ? "tar_list" : "zip_list";
      activeArchive = await api.invoke(cmd, { archivePath: path });
      const tarMode = isTarPath(path);
      document.getElementById("zip-ext-sel").disabled = tarMode;
      document.getElementById("zip-verify-btn").disabled = tarMode;
      document.getElementById("zip-view-meta").textContent =
        `${activeArchive.total_entries} эл. · Сжато ${fmtSize(activeArchive.file_size_bytes)} из ${fmtSize(activeArchive.total_uncompressed)} (−${activeArchive.ratio_pct.toFixed(1)}%)`;
      renderArchiveEntries();
    } catch (err) {
      document.getElementById("zip-view-tbody").innerHTML = `<tr><td colspan="5" class="empty-state">${esc(err)}</td></tr>`;
    }
  }

  function renderArchiveEntries() {
    if (!activeArchive) return;
    const q = archiveFilter.trim().toLowerCase();
    const list = (q ? activeArchive.entries.filter((e) => e.name.toLowerCase().includes(q)) : activeArchive.entries).slice();
    const mult = sortState.dir === "asc" ? 1 : -1;
    list.sort((a, b) => {
      if (a.is_dir !== b.is_dir) return a.is_dir ? -1 : 1;
      if (sortState.key === "name") return a.name.localeCompare(b.name, "ru", { sensitivity: "base" }) * mult;
      return ((a[sortState.key] || 0) - (b[sortState.key] || 0)) * mult;
    });
    const tbody = document.getElementById("zip-view-tbody");
    if (!list.length) {
      tbody.innerHTML = '<tr><td colspan="5" class="empty-state">Ничего не найдено</td></tr>';
      return;
    }
    tbody.innerHTML = list
      .map((e) => `<tr>
        <td style="width:30px"><input type="checkbox" class="zip-chk" value="${esc(e.name)}" /></td>
        <td title="${esc(e.name)}">${e.is_dir ? "📁 " : ""}${esc(e.name)}</td>
        <td class="num muted">${e.is_dir ? "—" : fmtSize(e.compressed_bytes)}</td>
        <td class="num muted">${e.is_dir ? "—" : fmtSize(e.size_bytes)}</td>
        <td class="num muted">${e.is_dir ? "" : `−${e.ratio_pct.toFixed(0)}%`}</td>
      </tr>`)
      .join("");
  }

  async function extractArchive(intoSubfolder, onlySelected) {
    if (!activeArchive) return;
    const base = parentDir(activeArchive.path);
    const stem = baseName(activeArchive.path).replace(/\.(zip|tar\.gz|tgz|tar)$/i, "");
    const destDir = intoSubfolder ? `${base}\\${stem}` : base;
    if (isTarPath(activeArchive.path)) {
      try {
        const cnt = await api.invoke("tar_extract", { archivePath: activeArchive.path, destDir });
        api.toast(`Извлечено файлов (TAR): ${cnt} → ${baseName(destDir)}`, "ok", 4500);
        api.refresh();
      } catch (err) { api.toast(`${err}`, "err", 5000); }
      return;
    }
    let selectedEntries = null;
    if (onlySelected) {
      selectedEntries = Array.from(document.querySelectorAll("#zip-view-tbody .zip-chk:checked")).map((c) => c.value);
      if (!selectedEntries.length) {
        api.toast("Отметьте файлы галочками для извлечения", "err");
        return;
      }
    }
    try {
      const cnt = await api.invoke("zip_extract", { archivePath: activeArchive.path, destDir, selectedEntries });
      api.toast(`Извлечено файлов: ${cnt} → ${baseName(destDir)}`, "ok", 4500);
      api.refresh();
    } catch (err) {
      api.toast(`${err}`, "err", 5000);
    }
  }

  return { init, openCreateDialog, openArchive };
})();

window.REInspector = (() => {
  "use strict";

  let api = null;
  let data = null;
  let activeTab = "general";
  let hashes = null;

  function esc(v) {
    return String(v ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }
  function fmtSize(b) {
    if (b >= 1024 ** 3) return `${(b / 1024 ** 3).toFixed(2)} ГБ`;
    if (b >= 1024 ** 2) return `${(b / 1024 ** 2).toFixed(1)} МБ`;
    if (b >= 1024) return `${(b / 1024).toFixed(0)} КБ`;
    return `${b} Б`;
  }
  function fmtDate(u) {
    if (!u) return "—";
    try { return new Date(u * 1000).toLocaleString("ru-RU"); } catch { return "—"; }
  }
  function fmtHexDump(bytes) {
    if (!bytes || !bytes.length) return "Файл пуст или недоступен";
    const lines = [];
    for (let i = 0; i < bytes.length; i += 16) {
      const slice = bytes.slice(i, i + 16);
      const off = i.toString(16).padStart(8, "0");
      const hex = slice.map((b) => b.toString(16).padStart(2, "0")).join(" ").padEnd(47, " ");
      const ascii = slice.map((b) => (b >= 32 && b < 127 ? String.fromCharCode(b) : ".")).join("");
      lines.push(`${off}  |  ${hex}  |  ${ascii}`);
    }
    return lines.join("\n");
  }

  function init(hostApi) {
    api = hostApi;
    document.getElementById("prop-close")?.addEventListener("click", () => api.closeModal("props-modal"));
    document.getElementById("prop-ok-btn")?.addEventListener("click", () => api.closeModal("props-modal"));
    document.getElementById("prop-win-btn")?.addEventListener("click", () => data && api.invoke("open_native_properties", { path: data.base.path }));
    document.querySelectorAll("#prop-tabs .insp-tab").forEach((btn) => {
      btn.addEventListener("click", () => {
        activeTab = btn.dataset.ptab;
        document.querySelectorAll("#prop-tabs .insp-tab").forEach((b) => b.classList.toggle("active", b === btn));
        renderTab();
      });
    });
  }

  async function open(path) {
    activeTab = "general";
    hashes = null;
    data = null;
    document.querySelectorAll("#prop-tabs .insp-tab").forEach((b) => b.classList.toggle("active", b.dataset.ptab === "general"));
    document.getElementById("prop-name").textContent = "Загрузка...";
    document.getElementById("prop-sub").textContent = path;
    document.getElementById("prop-body").innerHTML = '<div class="preview-empty">Глубокий анализ через Windows API...</div>';
    document.getElementById("props-modal").classList.remove("hidden", "closing");

    try {
      data = await api.invoke("get_deep_properties", { path });
      const b = data.base;
      document.getElementById("prop-name").textContent = b.name;
      const chips = [
        b.is_dir ? "Папка" : "Файл",
        data.fs_type || "",
        data.pe_arch || "",
        data.image_dims ? `${data.image_dims[0]}×${data.image_dims[1]}` : "",
      ].filter(Boolean);
      document.getElementById("prop-sub").innerHTML = chips.map((c) => `<span class="meta-badge">${esc(c)}</span>`).join(" ");
      renderTab();
    } catch (err) {
      document.getElementById("prop-body").innerHTML = `<div class="preview-empty">${esc(err)}</div>`;
    }
  }

  function renderTab() {
    const body = document.getElementById("prop-body");
    if (!data) return;
    const b = data.base;

    if (activeTab === "general") {
      const tags = api.getTags();
      const itemTagIds = new Set(api.getTagsForPath(b.path));
      const tagPills = tags.map((t) => {
        const on = itemTagIds.has(t.id);
        return `<button type="button" class="insp-tag-pill ${on ? "active" : ""}" style="--tc:${t.color}" data-ptag="${esc(t.id)}"><span class="tag-dot" style="background:${t.color}"></span>${esc(t.name)}</button>`;
      }).join("");

      let folderHtml = "";
      if (b.is_dir && data.ext_breakdown?.length) {
        const maxSz = Math.max(1, ...data.ext_breakdown.map((x) => x.size_bytes));
        const colors = ["#56ccf2", "#a78bfa", "#34d399", "#fbbf24", "#fb7185", "#60a5fa"];
        folderHtml = `<div class="prop-section"><h4>Распределение по типам файлов</h4>
          ${data.ext_breakdown.slice(0, 7).map((eb, i) => `
            <div class="ext-bar-row">
              <span class="ext-lbl">.${esc(eb.ext)} (${eb.count})</span>
              <div class="ext-track"><div class="ext-fill" style="width:${((eb.size_bytes / maxSz) * 100).toFixed(1)}%;background:${colors[i % colors.length]}"></div></div>
              <span class="ext-sz">${fmtSize(eb.size_bytes)}</span>
            </div>`).join("")}
        </div>`;
      }

      body.innerHTML = `
        <div class="prop-kv-grid">
          <div class="prop-kv wide"><span class="prop-k">Полный путь</span><span class="prop-v mono">${esc(b.path)}</span></div>
          <div class="prop-kv"><span class="prop-k">Расположение</span><span class="prop-v">${esc(b.parent || "—")}</span></div>
          <div class="prop-kv"><span class="prop-k">Диск / ФС</span><span class="prop-v">${esc(data.drive_root || "—")} · ${esc(data.fs_type || "—")}</span></div>
          <div class="prop-kv"><span class="prop-k">Размер</span><span class="prop-v">${fmtSize(b.size_bytes)} (${b.size_bytes.toLocaleString("ru-RU")} байт)</span></div>
          <div class="prop-kv"><span class="prop-k">На диске (GetCompressedFileSizeW)</span><span class="prop-v">${fmtSize(data.size_on_disk)} (${data.size_on_disk.toLocaleString("ru-RU")} байт)</span></div>
          <div class="prop-kv"><span class="prop-k">Создан</span><span class="prop-v">${fmtDate(b.created_unix)}</span></div>
          <div class="prop-kv"><span class="prop-k">Изменён</span><span class="prop-v">${fmtDate(b.modified_unix)}</span></div>
          <div class="prop-kv"><span class="prop-k">Последний доступ</span><span class="prop-v">${fmtDate(b.accessed_unix)}</span></div>
          <div class="prop-kv"><span class="prop-k">Владелец (NTFS Security)</span><span class="prop-v">${esc(data.owner || "Недоступно")}</span></div>
        </div>
        ${b.is_dir ? `<div class="prop-kv" style="margin-top:8px"><span class="prop-k">Содержимое папки</span><span class="prop-v">Файлов: ${b.folder_files ?? 0} · Подпапок: ${b.folder_dirs ?? 0}${b.truncated ? " (оценка)" : ""}</span></div>` : ""}
        <div class="prop-section"><h4>Тэги</h4><div class="insp-tag-row">${tagPills || '<span class="muted">Нет тэгов</span>'}</div></div>
        ${folderHtml}
      `;
      body.querySelectorAll("[data-ptag]").forEach((btn) => {
        btn.addEventListener("click", () => {
          api.toggleTagForPath(b.path, btn.dataset.ptag, b.is_dir);
          renderTab();
        });
      });
      return;
    }

    if (activeTab === "security") {
      body.innerHTML = `
        <div class="prop-section">
          <h4>Атрибуты Windows (SetFileAttributesW)</h4>
          <div class="attr-grid">
            <label class="attr-card"><input type="checkbox" id="ip-ro" ${data.is_readonly ? "checked" : ""} /><div><strong>Только чтение</strong><span>Защита от случайного изменения</span></div></label>
            <label class="attr-card"><input type="checkbox" id="ip-hid" ${data.is_hidden ? "checked" : ""} /><div><strong>Скрытый</strong><span>Скрывается в обычном режиме</span></div></label>
            <label class="attr-card"><input type="checkbox" id="ip-sys" ${data.is_system ? "checked" : ""} /><div><strong>Системный</strong><span>Пометка системного файла ОС</span></div></label>
            <label class="attr-card"><input type="checkbox" id="ip-arc" ${data.is_archive ? "checked" : ""} /><div><strong>Архивный</strong><span>Метка для резервного копирования</span></div></label>
          </div>
          <div style="margin-top:10px"><button id="ip-save-attr" class="cmd-btn accent" type="button">Применить атрибуты</button></div>
        </div>
        <div class="prop-kv-grid">
          <div class="prop-kv"><span class="prop-k">Владелец NTFS</span><span class="prop-v">${esc(data.owner || "—")}</span></div>
          <div class="prop-kv"><span class="prop-k">Сжатие / Шифрование</span><span class="prop-v">${data.is_compressed ? "Сжат (NTFS)" : "Нет"} · ${data.is_encrypted ? "Зашифрован (EFS)" : "Нет"}</span></div>
        </div>
      `;
      document.getElementById("ip-save-attr")?.addEventListener("click", async () => {
        try {
          await api.invoke("set_file_attributes_ext", {
            path: b.path,
            readonly: document.getElementById("ip-ro").checked,
            hidden: document.getElementById("ip-hid").checked,
            system: document.getElementById("ip-sys").checked,
            archive: document.getElementById("ip-arc").checked,
          });
          api.toast("Атрибуты обновлены", "ok");
          open(b.path);
          api.refresh();
        } catch (err) { api.toast(`${err}`, "err"); }
      });
      return;
    }

    if (activeTab === "hashes") {
      if (b.is_dir) {
        body.innerHTML = '<div class="preview-empty">Контрольные суммы вычисляются для отдельных файлов.</div>';
        return;
      }
      body.innerHTML = `
        <div class="prop-section">
          <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:10px">
            <h4 style="margin:0">Контрольные суммы (CRC32 / MD5 / SHA-1 / SHA-256)</h4>
            <button id="ip-calc-hashes" class="cmd-btn accent" type="button">${hashes ? "Пересчитать" : "Вычислить все"}</button>
          </div>
          <div id="ip-hashes-box">${hashes ? renderHashesRows(hashes) : '<div class="muted">Нажмите «Вычислить все» для проверки целостности файла.</div>'}</div>
        </div>
        <div class="prop-section">
          <h4>Сравнить с эталонным хэшем</h4>
          <input id="ip-hash-cmp" class="text-input" placeholder="Вставьте ожидаемый CRC32 / MD5 / SHA-1 / SHA-256..." spellcheck="false" />
          <div id="ip-hash-res" class="muted"></div>
        </div>
      `;
      const updateCmp = () => {
        const res = document.getElementById("ip-hash-res");
        const val = (document.getElementById("ip-hash-cmp").value || "").trim().toLowerCase();
        if (!val || !hashes) { res.textContent = ""; return; }
        const hit = Object.entries(hashes).find(([, v]) => v.toLowerCase() === val);
        res.innerHTML = hit
          ? `<span style="color:var(--emerald);font-weight:600">✓ Совпадает (${hit[0].toUpperCase()})</span>`
          : '<span style="color:var(--rose);font-weight:600">✗ Не совпадает ни с одним алгоритмом</span>';
      };
      document.getElementById("ip-hash-cmp")?.addEventListener("input", updateCmp);
      document.getElementById("ip-calc-hashes")?.addEventListener("click", async () => {
        const box = document.getElementById("ip-hashes-box");
        box.innerHTML = '<div class="muted">Вычисление хэшей...</div>';
        try {
          hashes = await api.invoke("compute_all_hashes", { path: b.path });
          box.innerHTML = renderHashesRows(hashes);
          box.querySelectorAll("[data-copy-h]").forEach((el) => el.addEventListener("click", () => api.copyStr(el.dataset.copyH, "Хэш скопирован")));
          updateCmp();
        } catch (err) { box.innerHTML = `<div style="color:var(--rose)">${esc(err)}</div>`; }
      });
      body.querySelectorAll("[data-copy-h]").forEach((el) => el.addEventListener("click", () => api.copyStr(el.dataset.copyH, "Хэш скопирован")));
      return;
    }

    if (activeTab === "meta") {
      const blocks = [];
      if (data.image_dims) {
        const [w, h] = data.image_dims;
        const mp = ((w * h) / 1e6).toFixed(2);
        blocks.push(`<div class="prop-section"><h4>Изображение</h4><div class="prop-kv-grid">
          <div class="prop-kv"><span class="prop-k">Разрешение</span><span class="prop-v">${w} × ${h} px</span></div>
          <div class="prop-kv"><span class="prop-k">Мегапиксели</span><span class="prop-v">${mp} МП</span></div>
        </div></div>`);
      }
      if (data.text_lines !== null && data.text_lines !== undefined) {
        blocks.push(`<div class="prop-section"><h4>Текстовая статистика</h4><div class="prop-kv-grid">
          <div class="prop-kv"><span class="prop-k">Строк / Слов</span><span class="prop-v">${data.text_lines} / ${data.text_words}</span></div>
          <div class="prop-kv"><span class="prop-k">Символов</span><span class="prop-v">${data.text_chars}</span></div>
          <div class="prop-kv"><span class="prop-k">Кодировка</span><span class="prop-v">${esc(data.text_encoding)}</span></div>
          <div class="prop-kv"><span class="prop-k">Переводы строк</span><span class="prop-v">${esc(data.text_line_ending)}</span></div>
        </div></div>`);
      }
      if (data.zip_entries_count !== null && data.zip_entries_count !== undefined) {
        blocks.push(`<div class="prop-section"><h4>Архив ZIP</h4><div class="prop-kv-grid">
          <div class="prop-kv"><span class="prop-k">Элементов внутри</span><span class="prop-v">${data.zip_entries_count}</span></div>
          <div class="prop-kv"><span class="prop-k">Размер без сжатия</span><span class="prop-v">${fmtSize(data.zip_uncompressed_bytes || 0)}</span></div>
        </div></div>`);
      }
      if (b.file_version || b.company_name || b.file_description || data.pe_arch) {
        blocks.push(`<div class="prop-section"><h4>Версия и исполняемый файл (VersionInfo / PE)</h4><div class="prop-kv-grid">
          <div class="prop-kv"><span class="prop-k">Архитектура PE</span><span class="prop-v">${esc(data.pe_arch || "—")}</span></div>
          <div class="prop-kv"><span class="prop-k">Версия файла</span><span class="prop-v">${esc(b.file_version || "—")}</span></div>
          <div class="prop-kv"><span class="prop-k">Компания</span><span class="prop-v">${esc(b.company_name || "—")}</span></div>
          <div class="prop-kv"><span class="prop-k">Продукт</span><span class="prop-v">${esc(b.product_name || "—")}</span></div>
          <div class="prop-kv wide"><span class="prop-k">Описание</span><span class="prop-v">${esc(b.file_description || "—")}</span></div>
          <div class="prop-kv wide"><span class="prop-k">Авторские права</span><span class="prop-v">${esc(b.legal_copyright || "—")}</span></div>
        </div></div>`);
      }
      if (b.is_dir && data.top_files?.length) {
        blocks.push(`<div class="prop-section"><h4>Топ-10 самых тяжёлых файлов в папке</h4>
          ${data.top_files.map((f) => `<div class="batch-prev-row"><span>${esc(f.name)}</span><span>${fmtSize(f.size_bytes)}</span></div>`).join("")}
        </div>`);
      }
      body.innerHTML = blocks.length ? blocks.join("") : '<div class="preview-empty">Дополнительные метаданные не обнаружены.</div>';
      return;
    }

    if (activeTab === "hex") {
      const hasZone = (data.ntfs_streams || []).some((s) => s.name.toLowerCase().includes("zone.identifier"));
      body.innerHTML = `
        <div class="prop-section">
          <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:8px">
            <h4 style="margin:0">Альтернативные потоки NTFS (ADS)</h4>
            ${hasZone ? '<button id="ip-unblock" class="cmd-btn accent" type="button">Разблокировать (удалить Zone.Identifier)</button>' : ""}
          </div>
          ${data.ntfs_streams?.length
            ? data.ntfs_streams.map((s) => `<div class="batch-prev-row"><span class="mono">${esc(s.name)}</span><span>${fmtSize(s.size_bytes)}</span></div>`).join("")
            : '<div class="muted">Потоки не обнаружены (или не NTFS).</div>'}
        </div>
        ${!b.is_dir ? `<div class="prop-section">
          <h4>Сигнатура (Magic Bytes) и Hex-дамп (512 байт)</h4>
          <div style="margin-bottom:8px"><span class="meta-badge" style="color:var(--accent)">${esc(data.magic_label || "Unknown")}</span></div>
          <pre class="preview-code" style="max-height:260px;font-size:10.5px">${esc(fmtHexDump(data.hex_preview))}</pre>
        </div>` : ""}
      `;
      document.getElementById("ip-unblock")?.addEventListener("click", async () => {
        try {
          await api.invoke("unblock_file", { path: b.path });
          api.toast("Файл разблокирован (Zone.Identifier удалён)", "ok");
          open(b.path);
        } catch (err) { api.toast(`${err}`, "err"); }
      });
      return;
    }

    if (activeTab === "actions") {
      body.innerHTML = `<div class="prop-section"><h4>Быстрые действия и экспорт</h4>
        <div class="insp-actions-grid">
          <button class="cmd-btn accent" type="button" id="ia-ow">Открыть с помощью…</button>
          <button class="cmd-btn" type="button" id="ia-zip">Упаковать в .zip</button>
          <button class="cmd-btn" type="button" id="ia-report">Копировать отчёт (Markdown)</button>
          <button class="cmd-btn" type="button" id="ia-copy-win">Копировать путь Windows</button>
          <button class="cmd-btn" type="button" id="ia-copy-uri">Копировать file:/// URI</button>
          <button class="cmd-btn" type="button" id="ia-term">Открыть PowerShell</button>
          <button class="cmd-btn" type="button" id="ia-win">Классические свойства Windows</button>
        </div>
      </div>`;
      document.getElementById("ia-ow")?.addEventListener("click", () => api.openWithNative(b.path));
      document.getElementById("ia-zip")?.addEventListener("click", () => { api.closeModal("props-modal"); api.openZipCreate([b.path]); });
      document.getElementById("ia-copy-win")?.addEventListener("click", () => api.copyStr(b.path, "Путь скопирован"));
      document.getElementById("ia-copy-uri")?.addEventListener("click", () => api.copyStr(`file:///${b.path.replace(/\\/g, "/")}`, "URI скопирован"));
      document.getElementById("ia-term")?.addEventListener("click", () => api.invoke("open_in_terminal", { dir: b.is_dir ? b.path : b.parent }));
      document.getElementById("ia-win")?.addEventListener("click", () => api.invoke("open_native_properties", { path: b.path }));
      document.getElementById("ia-report")?.addEventListener("click", () => {
        const md = [
          `# ${b.name}`,
          `- Путь: \`${b.path}\``,
          `- Размер: ${fmtSize(b.size_bytes)} (на диске: ${fmtSize(data.size_on_disk)})`,
          `- Владелец: ${data.owner || "—"}`,
          `- ФС: ${data.fs_type || "—"}`,
          `- Сигнатура: ${data.magic_label || "—"}`,
          hashes ? `- SHA-256: \`${hashes.sha256}\`` : "",
        ].filter(Boolean).join("\n");
        api.copyStr(md, "Отчёт скопирован в буфер");
      });
    }
  }

  function renderHashesRows(h) {
    return Object.entries(h).map(([k, v]) => `
      <div class="prop-kv hash-kv" data-copy-h="${esc(v)}" title="Нажмите, чтобы скопировать">
        <span class="prop-k">${k.toUpperCase()}</span>
        <span class="prop-v mono" style="color:var(--emerald);font-size:11px;cursor:pointer">${esc(v)}</span>
      </div>`).join("");
  }

  return { init, open };
})();

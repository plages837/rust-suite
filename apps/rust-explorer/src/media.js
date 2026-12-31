window.REMedia = (() => {
  "use strict";

  const PHOTO_EXTS = new Set(["png", "jpg", "jpeg", "webp", "gif", "bmp"]);
  const VIDEO_EXTS = new Set(["mp4", "webm", "mkv", "mov", "m4v"]);
  const PHOTO_BGS = ["bg-dark", "bg-slate", "bg-checker"];
  const SVG_PLAY = '<svg viewBox="0 0 16 16" fill="currentColor"><polygon points="4.5,3 13,8 4.5,13"/></svg>';
  const SVG_PAUSE = '<svg viewBox="0 0 16 16" fill="currentColor"><rect x="4" y="3" width="3" height="10" rx="0.8"/><rect x="9" y="3" width="3" height="10" rx="0.8"/></svg>';

  let api = null;
  let photoState = { list: [], idx: 0, zoom: 1, rot: 0, flip: 1, panX: 0, panY: 0, bgIdx: 0, slideshow: null };
  let videoState = { list: [], idx: 0, loop: false, autoplay: true, hudTimer: null, scrubbing: false, abA: null, abB: null, subUrl: null, subOn: false };
  let galleryState = { items: [], filter: "all", heroIdx: 0 };

  function esc(v) {
    return String(v ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }
  function fmtSize(b) {
    if (b >= 1024 ** 3) return `${(b / 1024 ** 3).toFixed(2)} ГБ`;
    if (b >= 1024 ** 2) return `${(b / 1024 ** 2).toFixed(1)} МБ`;
    if (b >= 1024) return `${(b / 1024).toFixed(0)} КБ`;
    return `${b} Б`;
  }
  function fmtTime(sec) {
    if (!Number.isFinite(sec) || sec < 0) return "0:00";
    const h = Math.floor(sec / 3600);
    const m = Math.floor((sec % 3600) / 60);
    const s = Math.floor(sec % 60);
    return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}` : `${m}:${String(s).padStart(2, "0")}`;
  }
  function baseName(p) { return String(p || "").split(/[\\/]/).pop() || p; }
  function extOf(p) {
    const nm = baseName(p);
    const d = nm.lastIndexOf(".");
    return d >= 0 ? nm.slice(d + 1).toLowerCase() : "";
  }
  function isPhotoPath(p) { return PHOTO_EXTS.has(extOf(p)); }
  function isVideoPath(p) { return VIDEO_EXTS.has(extOf(p)); }

  function saveVidPos(path, sec) {
    try {
      const m = JSON.parse(localStorage.getItem("re_vid_pos") || "{}");
      if (sec > 5) m[path.toLowerCase()] = sec;
      else delete m[path.toLowerCase()];
      localStorage.setItem("re_vid_pos", JSON.stringify(m));
    } catch {}
  }
  function loadVidPos(path) {
    try { return JSON.parse(localStorage.getItem("re_vid_pos") || "{}")[path.toLowerCase()] || 0; }
    catch { return 0; }
  }

  function applyPhotoTransform() {
    const img = document.getElementById("photo-stage-img");
    if (!img) return;
    img.style.transform = `translate(${photoState.panX}px, ${photoState.panY}px) scale(${photoState.zoom}) scaleX(${photoState.flip}) rotate(${photoState.rot}deg)`;
    document.getElementById("photo-zoom-label").textContent = `${Math.round(photoState.zoom * 100)}%`;
  }

  async function preloadNeighbors() {
    if (photoState.list.length < 2) return;
    const prev = photoState.list[(photoState.idx - 1 + photoState.list.length) % photoState.list.length];
    const next = photoState.list[(photoState.idx + 1) % photoState.list.length];
    for (const p of [prev, next]) {
      api.invoke("register_media_url", { path: p }).then((u) => { const im = new Image(); im.src = u; }).catch(() => {});
    }
  }

  async function showCurrentPhoto() {
    const path = photoState.list[photoState.idx];
    if (!path) return;
    photoState.zoom = 1; photoState.rot = 0; photoState.flip = 1; photoState.panX = 0; photoState.panY = 0;
    document.getElementById("photo-title").textContent = baseName(path);
    document.getElementById("photo-counter").textContent = `${photoState.idx + 1} / ${photoState.list.length}`;
    document.getElementById("photo-dims").textContent = "Загрузка...";
    const img = document.getElementById("photo-stage-img");
    img.style.opacity = "0.4";
    applyPhotoTransform();

    try {
      const url = await api.invoke("register_media_url", { path });
      img.onload = () => {
        img.style.opacity = "1";
        document.getElementById("photo-dims").textContent = `${img.naturalWidth} × ${img.naturalHeight}`;
      };
      img.src = url;
      preloadNeighbors();
    } catch (err) {
      document.getElementById("photo-dims").textContent = `${err}`;
    }

    const strip = document.getElementById("photo-filmstrip");
    strip.innerHTML = photoState.list.slice(0, 60).map((p, i) => {
      const cls = i === photoState.idx ? "active" : "";
      const thumb = api.getCachedThumb(p);
      return `<button type="button" class="film-item ${cls}" data-fidx="${i}" title="${esc(baseName(p))}">${thumb ? `<img src="${thumb}" alt="" />` : `<span>${i + 1}</span>`}</button>`;
    }).join("");
    strip.querySelector(".film-item.active")?.scrollIntoView({ behavior: "smooth", inline: "center", block: "nearest" });
  }

  function stopSlideshow() {
    if (photoState.slideshow) {
      clearInterval(photoState.slideshow);
      photoState.slideshow = null;
      document.getElementById("photo-play")?.classList.remove("active");
    }
  }

  async function openPhoto(path, list = null) {
    photoState.list = (list && list.length) ? list.slice() : [path];
    photoState.idx = Math.max(0, photoState.list.findIndex((p) => p.toLowerCase() === path.toLowerCase()));
    document.getElementById("photo-modal").classList.remove("hidden", "closing");
    await showCurrentPhoto();
  }

  function closePhoto() { stopSlideshow(); api.closeModal("photo-modal"); }

  function flashCenterIcon(isPlaying) {
    const el = document.getElementById("video-center-ico");
    if (!el) return;
    el.innerHTML = isPlaying ? SVG_PLAY : SVG_PAUSE;
    el.classList.remove("hidden");
    el.style.animation = "none";
    void el.offsetWidth;
    el.style.animation = "centerPop 0.42s ease forwards";
  }

  function resetHudTimer() {
    const shell = document.getElementById("video-shell");
    const vid = document.getElementById("video-el");
    if (!shell) return;
    shell.classList.remove("hud-hidden");
    clearTimeout(videoState.hudTimer);
    if (vid && !vid.paused) {
      videoState.hudTimer = setTimeout(() => shell.classList.add("hud-hidden"), 2500);
    }
  }

  function srtToVtt(srt) {
    return "WEBVTT\n\n" + String(srt || "")
      .replace(/\r\n/g, "\n")
      .replace(/(\d{2}:\d{2}:\d{2}),(\d{3})/g, "$1.$2");
  }

  function clearVideoTrack() {
    const vid = document.getElementById("video-el");
    vid?.querySelectorAll("track").forEach((t) => t.remove());
    if (videoState.subUrl) { URL.revokeObjectURL(videoState.subUrl); videoState.subUrl = null; }
    videoState.subOn = false;
    document.getElementById("video-cc-btn")?.classList.remove("active");
  }

  async function loadSiblingSubtitles(videoPath) {
    clearVideoTrack();
    try {
      const sub = await api.invoke("find_subtitles_for_video", { videoPath });
      if (!sub) return;
      const vttText = sub.format === "srt" ? srtToVtt(sub.content) : sub.content;
      const blob = new Blob([vttText], { type: "text/vtt" });
      videoState.subUrl = URL.createObjectURL(blob);
      const vid = document.getElementById("video-el");
      const track = document.createElement("track");
      track.kind = "subtitles";
      track.label = "Субтитры";
      track.srclang = "ru";
      track.src = videoState.subUrl;
      track.default = true;
      vid.appendChild(track);
      videoState.subOn = true;
      if (vid.textTracks?.[0]) vid.textTracks[0].mode = "showing";
      document.getElementById("video-cc-btn")?.classList.add("active");
      api.toast(`Подключены субтитры (.${sub.format})`, "ok", 2600);
    } catch {}
  }

  async function showCurrentVideo() {
    const path = videoState.list[videoState.idx];
    if (!path) return;
    videoState.abA = null;
    videoState.abB = null;
    const abBtn = document.getElementById("video-ab-btn");
    if (abBtn) { abBtn.textContent = "A–B"; abBtn.classList.remove("active"); }
    const vid = document.getElementById("video-el");
    document.getElementById("video-error-box").classList.add("hidden");
    document.getElementById("video-title").textContent = baseName(path);
    document.getElementById("video-counter").textContent = `${videoState.idx + 1} / ${videoState.list.length}`;
    document.getElementById("video-time").textContent = "0:00 / 0:00";
    document.getElementById("video-played").style.width = "0%";
    document.getElementById("video-thumb").style.left = "0%";
    document.getElementById("video-buffered").style.width = "0%";
    try {
      const url = await api.invoke("register_media_url", { path });
      vid.src = url;
      vid.loop = videoState.loop;
      vid.onloadedmetadata = () => {
        const saved = loadVidPos(path);
        if (saved > 5 && vid.duration > 30 && saved < vid.duration - 5) {
          vid.currentTime = saved;
          api.toast(`Продолжено с ${fmtTime(saved)}`, "ok", 2600);
        }
      };
      loadSiblingSubtitles(path);
      await vid.play().catch(() => {});
      document.getElementById("video-play-btn").innerHTML = vid.paused ? SVG_PLAY : SVG_PAUSE;
      resetHudTimer();
    } catch (err) {
      api.toast(`${err}`, "err");
    }
  }

  async function openVideo(path, list = null) {
    videoState.list = (list && list.length) ? list.slice() : [path];
    videoState.idx = Math.max(0, videoState.list.findIndex((p) => p.toLowerCase() === path.toLowerCase()));
    document.getElementById("video-modal").classList.remove("hidden", "closing");
    await showCurrentVideo();
  }

  function closeVideo() {
    clearTimeout(videoState.hudTimer);
    clearVideoTrack();
    const vid = document.getElementById("video-el");
    const cur = videoState.list[videoState.idx];
    if (cur && vid && vid.duration > 30) saveVidPos(cur, vid.currentTime);
    if (vid) { vid.pause(); vid.removeAttribute("src"); vid.load(); }
    document.getElementById("video-shell")?.classList.remove("hud-hidden");
    api.closeModal("video-modal");
  }

  function init(hostApi) {
    api = hostApi;

    // Photo Viewer
    document.getElementById("photo-close")?.addEventListener("click", closePhoto);
    document.getElementById("photo-prev")?.addEventListener("click", () => {
      photoState.idx = (photoState.idx - 1 + photoState.list.length) % photoState.list.length;
      showCurrentPhoto();
    });
    document.getElementById("photo-next")?.addEventListener("click", () => {
      photoState.idx = (photoState.idx + 1) % photoState.list.length;
      showCurrentPhoto();
    });
    document.getElementById("photo-zoom-in")?.addEventListener("click", () => { photoState.zoom = Math.min(6, photoState.zoom * 1.25); applyPhotoTransform(); });
    document.getElementById("photo-zoom-out")?.addEventListener("click", () => { photoState.zoom = Math.max(0.2, photoState.zoom / 1.25); applyPhotoTransform(); });
    document.getElementById("photo-zoom-fit")?.addEventListener("click", () => { photoState.zoom = 1; photoState.panX = 0; photoState.panY = 0; applyPhotoTransform(); });
    document.getElementById("photo-rot-l")?.addEventListener("click", () => { photoState.rot -= 90; applyPhotoTransform(); });
    document.getElementById("photo-rot-r")?.addEventListener("click", () => { photoState.rot += 90; applyPhotoTransform(); });
    document.getElementById("photo-flip")?.addEventListener("click", () => { photoState.flip *= -1; applyPhotoTransform(); });
    document.getElementById("photo-bg-btn")?.addEventListener("click", () => {
      const stage = document.getElementById("photo-stage");
      stage.classList.remove(...PHOTO_BGS);
      photoState.bgIdx = (photoState.bgIdx + 1) % PHOTO_BGS.length;
      stage.classList.add(PHOTO_BGS[photoState.bgIdx]);
    });
    document.getElementById("photo-play")?.addEventListener("click", (ev) => {
      if (photoState.slideshow) { stopSlideshow(); return; }
      ev.currentTarget.classList.add("active");
      photoState.slideshow = setInterval(() => {
        photoState.idx = (photoState.idx + 1) % photoState.list.length;
        showCurrentPhoto();
      }, 3000);
    });
    document.getElementById("photo-copy")?.addEventListener("click", async () => {
      const img = document.getElementById("photo-stage-img");
      if (!img.naturalWidth) return;
      try {
        const cv = document.createElement("canvas");
        cv.width = img.naturalWidth; cv.height = img.naturalHeight;
        cv.getContext("2d").drawImage(img, 0, 0);
        cv.toBlob(async (blob) => {
          if (!blob) return;
          try {
            await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
            api.toast("Изображение скопировано в буфер", "ok");
          } catch { api.toast("Не удалось скопировать изображение", "err"); }
        }, "image/png");
      } catch { api.toast("Ошибка копирования изображения", "err"); }
    });
    document.getElementById("photo-delete")?.addEventListener("click", async () => {
      const p = photoState.list[photoState.idx];
      if (!p) return;
      try {
        await api.invoke("delete_items", { paths: [p], permanent: false });
        api.toast("Перемещено в корзину", "ok");
        photoState.list.splice(photoState.idx, 1);
        api.refresh();
        if (!photoState.list.length) { closePhoto(); return; }
        photoState.idx = Math.min(photoState.idx, photoState.list.length - 1);
        showCurrentPhoto();
      } catch (err) { api.toast(`${err}`, "err"); }
    });
    document.getElementById("photo-open-with")?.addEventListener("click", () => {
      const p = photoState.list[photoState.idx]; if (p) api.openWithNative(p);
    });
    document.getElementById("photo-convert-btn")?.addEventListener("click", async () => {
      const p = photoState.list[photoState.idx];
      const img = document.getElementById("photo-stage-img");
      const fmt = document.getElementById("photo-conv-fmt")?.value || "png";
      if (!p || !img.naturalWidth) return;
      try {
        const cv = document.createElement("canvas");
        cv.width = img.naturalWidth; cv.height = img.naturalHeight;
        const ctx = cv.getContext("2d");
        if (fmt === "jpeg") { ctx.fillStyle = "#111"; ctx.fillRect(0, 0, cv.width, cv.height); }
        ctx.drawImage(img, 0, 0);
        const dataBase64 = cv.toDataURL(`image/${fmt}`, 0.92);
        const ext = fmt === "jpeg" ? "jpg" : fmt;
        const destPath = p.replace(/\.[^.\\/]+$/, "") + `_converted.${ext}`;
        const saved = await api.invoke("save_base64_file", { destPath, dataBase64 });
        api.toast(`Сохранено: ${baseName(saved)}`, "ok", 4000);
        api.refresh();
      } catch (err) { api.toast(`${err}`, "err"); }
    });
    document.getElementById("photo-wall-btn")?.addEventListener("click", async () => {
      const p = photoState.list[photoState.idx]; if (!p) return;
      try {
        await api.invoke("set_wallpaper", { path: p });
        api.toast("Обои рабочего стола обновлены!", "ok", 4000);
      } catch (err) { api.toast(`${err}`, "err"); }
    });
    document.getElementById("photo-tag-btn")?.addEventListener("click", () => {
      const p = photoState.list[photoState.idx]; if (p && api.openTags) api.openTags([p]);
    });
    document.getElementById("photo-props")?.addEventListener("click", () => {
      const p = photoState.list[photoState.idx]; if (p) api.openProps(p);
    });
    document.getElementById("photo-filmstrip")?.addEventListener("click", (ev) => {
      const btn = ev.target.closest("[data-fidx]"); if (!btn) return;
      photoState.idx = Number(btn.dataset.fidx); showCurrentPhoto();
    });

    const stage = document.getElementById("photo-stage");
    stage?.addEventListener("dblclick", (ev) => {
      if (ev.target.closest("button")) return;
      if (photoState.zoom > 1.1) { photoState.zoom = 1; photoState.panX = 0; photoState.panY = 0; }
      else photoState.zoom = 2;
      applyPhotoTransform();
    });
    stage?.addEventListener("wheel", (ev) => {
      ev.preventDefault();
      photoState.zoom = Math.max(0.2, Math.min(6, photoState.zoom * (ev.deltaY < 0 ? 1.15 : 0.87)));
      applyPhotoTransform();
    }, { passive: false });
    stage?.addEventListener("pointerdown", (ev) => {
      if (photoState.zoom <= 1) return;
      const sx = ev.clientX - photoState.panX, sy = ev.clientY - photoState.panY;
      const onMove = (m) => { photoState.panX = m.clientX - sx; photoState.panY = m.clientY - sy; applyPhotoTransform(); };
      const onUp = () => { window.removeEventListener("pointermove", onMove); window.removeEventListener("pointerup", onUp); };
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
    });

    // Cinema Video Player
    const vid = document.getElementById("video-el");
    const vidShell = document.getElementById("video-shell");
    const progWrap = document.getElementById("video-progress-wrap");
    const playedEl = document.getElementById("video-played");
    const thumbEl = document.getElementById("video-thumb");
    const bufEl = document.getElementById("video-buffered");
    const hoverTimeEl = document.getElementById("video-hover-time");

    vidShell?.addEventListener("pointermove", resetHudTimer);
    document.getElementById("video-close")?.addEventListener("click", closeVideo);
    document.getElementById("video-err-sys")?.addEventListener("click", () => {
      const p = videoState.list[videoState.idx]; if (p) api.invoke("open_item", { path: p });
    });
    document.getElementById("video-err-ow")?.addEventListener("click", () => {
      const p = videoState.list[videoState.idx]; if (p) api.openWithNative(p);
    });
    vid?.addEventListener("error", () => {
      document.getElementById("video-error-box").classList.remove("hidden");
    });
    vid?.addEventListener("click", () => {
      if (vid.paused) vid.play().catch(() => {}); else vid.pause();
      flashCenterIcon(!vid.paused);
    });
    vid?.addEventListener("dblclick", () => document.getElementById("video-fs").click());
    vid?.addEventListener("play", () => { document.getElementById("video-play-btn").innerHTML = SVG_PAUSE; resetHudTimer(); });
    vid?.addEventListener("pause", () => { document.getElementById("video-play-btn").innerHTML = SVG_PLAY; vidShell?.classList.remove("hud-hidden"); });
    vid?.addEventListener("ended", () => {
      const cur = videoState.list[videoState.idx];
      if (cur) saveVidPos(cur, 0);
      if (videoState.autoplay && videoState.list.length > 1) {
        videoState.idx = (videoState.idx + 1) % videoState.list.length;
        showCurrentVideo();
      }
    });
    vid?.addEventListener("timeupdate", () => {
      if (videoState.abA !== null && videoState.abB !== null && vid.currentTime >= videoState.abB) {
        vid.currentTime = videoState.abA;
      }
      if (!vid.duration || videoState.scrubbing) return;
      const pct = (vid.currentTime / vid.duration) * 100;
      playedEl.style.width = `${pct}%`;
      thumbEl.style.left = `${pct}%`;
      document.getElementById("video-time").textContent = `${fmtTime(vid.currentTime)} / ${fmtTime(vid.duration)}`;
    });
    vid?.addEventListener("progress", () => {
      if (!vid.duration || !vid.buffered.length) return;
      const end = vid.buffered.end(vid.buffered.length - 1);
      bufEl.style.width = `${Math.min(100, (end / vid.duration) * 100)}%`;
    });

    const scrubTo = (clientX) => {
      if (!vid.duration) return;
      const r = progWrap.getBoundingClientRect();
      const frac = Math.max(0, Math.min(1, (clientX - r.left) / r.width));
      playedEl.style.width = `${frac * 100}%`;
      thumbEl.style.left = `${frac * 100}%`;
      vid.currentTime = frac * vid.duration;
    };
    progWrap?.addEventListener("pointermove", (ev) => {
      if (!vid.duration) return;
      const r = progWrap.getBoundingClientRect();
      const frac = Math.max(0, Math.min(1, (ev.clientX - r.left) / r.width));
      hoverTimeEl.classList.remove("hidden");
      hoverTimeEl.style.left = `${frac * 100}%`;
      hoverTimeEl.textContent = fmtTime(frac * vid.duration);
      if (videoState.scrubbing) scrubTo(ev.clientX);
    });
    progWrap?.addEventListener("pointerleave", () => hoverTimeEl.classList.add("hidden"));
    progWrap?.addEventListener("pointerdown", (ev) => {
      videoState.scrubbing = true;
      scrubTo(ev.clientX);
      const onMove = (m) => scrubTo(m.clientX);
      const onUp = () => { videoState.scrubbing = false; window.removeEventListener("pointermove", onMove); window.removeEventListener("pointerup", onUp); };
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
    });

    document.getElementById("video-play-btn")?.addEventListener("click", () => {
      if (vid.paused) vid.play().catch(() => {}); else vid.pause();
    });
    document.getElementById("video-back10")?.addEventListener("click", () => { vid.currentTime = Math.max(0, vid.currentTime - 10); });
    document.getElementById("video-fwd10")?.addEventListener("click", () => { vid.currentTime = Math.min(vid.duration || 0, vid.currentTime + 10); });
    document.getElementById("video-frame-prev")?.addEventListener("click", () => { vid.pause(); vid.currentTime = Math.max(0, vid.currentTime - 1 / 30); });
    document.getElementById("video-frame-next")?.addEventListener("click", () => { vid.pause(); vid.currentTime = Math.min(vid.duration || 0, vid.currentTime + 1 / 30); });
    document.getElementById("video-vol")?.addEventListener("input", (ev) => { vid.volume = Number(ev.target.value); vid.muted = vid.volume === 0; });
    document.getElementById("video-mute")?.addEventListener("click", (ev) => { vid.muted = !vid.muted; ev.currentTarget.classList.toggle("active", vid.muted); });
    document.getElementById("video-speed")?.addEventListener("change", (ev) => { vid.playbackRate = Number(ev.target.value); });
    document.getElementById("video-loop")?.addEventListener("click", (ev) => { videoState.loop = !videoState.loop; vid.loop = videoState.loop; ev.currentTarget.classList.toggle("active", videoState.loop); });
    document.getElementById("video-ab-btn")?.addEventListener("click", (ev) => {
      if (videoState.abA === null) {
        videoState.abA = vid.currentTime;
        ev.currentTarget.textContent = `A:${fmtTime(videoState.abA)}`;
        ev.currentTarget.classList.add("active");
      } else if (videoState.abB === null) {
        if (vid.currentTime > videoState.abA + 0.5) {
          videoState.abB = vid.currentTime;
          ev.currentTarget.textContent = "A⇄B";
          api.toast(`Цикл ${fmtTime(videoState.abA)} — ${fmtTime(videoState.abB)}`, "ok", 2500);
        } else {
          videoState.abA = null; videoState.abB = null;
          ev.currentTarget.textContent = "A–B"; ev.currentTarget.classList.remove("active");
        }
      } else {
        videoState.abA = null; videoState.abB = null;
        ev.currentTarget.textContent = "A–B"; ev.currentTarget.classList.remove("active");
      }
    });
    document.getElementById("video-cc-btn")?.addEventListener("click", () => {
      const tr = vid.textTracks?.[0];
      if (!tr) { api.toast("Файл субтитров (.srt / .vtt) рядом не найден"); return; }
      videoState.subOn = !videoState.subOn;
      tr.mode = videoState.subOn ? "showing" : "hidden";
      document.getElementById("video-cc-btn")?.classList.toggle("active", videoState.subOn);
    });
    document.getElementById("video-auto")?.addEventListener("click", (ev) => { videoState.autoplay = !videoState.autoplay; ev.currentTarget.classList.toggle("active", videoState.autoplay); });
    document.getElementById("video-pip")?.addEventListener("click", () => {
      if (document.pictureInPictureElement) document.exitPictureInPicture().catch(() => {});
      else vid.requestPictureInPicture?.().catch(() => {});
    });
    document.getElementById("video-fs")?.addEventListener("click", () => {
      if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
      else vidShell.requestFullscreen?.().catch(() => {});
    });
    document.getElementById("video-shot")?.addEventListener("click", () => {
      if (!vid.videoWidth) return;
      const cv = document.createElement("canvas");
      cv.width = vid.videoWidth; cv.height = vid.videoHeight;
      cv.getContext("2d").drawImage(vid, 0, 0);
      const a = document.createElement("a");
      a.href = cv.toDataURL("image/png");
      a.download = `frame-${Math.floor(vid.currentTime)}s.png`;
      a.click();
      api.toast("Скриншот кадра сохранён", "ok");
    });
    document.getElementById("video-prev")?.addEventListener("click", () => {
      videoState.idx = (videoState.idx - 1 + videoState.list.length) % videoState.list.length;
      showCurrentVideo();
    });
    document.getElementById("video-next")?.addEventListener("click", () => {
      videoState.idx = (videoState.idx + 1) % videoState.list.length;
      showCurrentVideo();
    });
    document.getElementById("video-open-with")?.addEventListener("click", () => {
      const p = videoState.list[videoState.idx]; if (p) api.openWithNative(p);
    });

    window.addEventListener("keydown", (ev) => {
      const photoOpen = !document.getElementById("photo-modal")?.classList.contains("hidden");
      const videoOpen = !document.getElementById("video-modal")?.classList.contains("hidden");
      const propsOpen = !document.getElementById("props-modal")?.classList.contains("hidden");
      if (propsOpen) return;
      if (photoOpen) {
        if (ev.key === "Escape") closePhoto();
        else if (ev.key === "ArrowRight") document.getElementById("photo-next").click();
        else if (ev.key === "ArrowLeft") document.getElementById("photo-prev").click();
        else if (ev.key === "Delete") document.getElementById("photo-delete").click();
      } else if (videoOpen) {
        if (ev.key === "Escape") closeVideo();
        else if (ev.key === " " || ev.key.toLowerCase() === "k") { ev.preventDefault(); document.getElementById("video-play-btn").click(); flashCenterIcon(!vid.paused); }
        else if (ev.key === "ArrowRight" || ev.key.toLowerCase() === "l") document.getElementById("video-fwd10").click();
        else if (ev.key === "ArrowLeft" || ev.key.toLowerCase() === "j") document.getElementById("video-back10").click();
        else if (ev.key === ",") document.getElementById("video-frame-prev").click();
        else if (ev.key === ".") document.getElementById("video-frame-next").click();
        else if (ev.key.toLowerCase() === "m") document.getElementById("video-mute").click();
        else if (ev.key.toLowerCase() === "c") document.getElementById("video-cc-btn")?.click();
        else if (ev.key.toLowerCase() === "f") document.getElementById("video-fs").click();
        else if (/^[0-9]$/.test(ev.key) && vid.duration) vid.currentTime = (Number(ev.key) / 10) * vid.duration;
      }
    });
  }

  function renderGalleryView(container, entries, titleLabel = "Галерея") {
    galleryState.items = entries.filter((e) => isPhotoPath(e.path) || isVideoPath(e.path));
    const filtered = galleryState.items.filter((e) => {
      if (galleryState.filter === "photo") return isPhotoPath(e.path);
      if (galleryState.filter === "video") return isVideoPath(e.path);
      return true;
    });
    galleryState.heroIdx = Math.min(galleryState.heroIdx, Math.max(0, filtered.length - 1));
    const hero = filtered[galleryState.heroIdx] || null;
    const photosList = filtered.filter((e) => isPhotoPath(e.path)).map((e) => e.path);
    const videosList = filtered.filter((e) => isVideoPath(e.path)).map((e) => e.path);

    if (!galleryState.items.length) {
      container.innerHTML = `<div class="empty-state">В разделе «${esc(titleLabel)}» нет фотографий или видео</div>`;
      return;
    }

    const heroHtml = hero ? `<div class="gallery-hero">
      <div class="gallery-hero-media">
        ${isVideoPath(hero.path)
          ? '<div class="gal-vid-placeholder"><span class="gal-play-circle">▶</span><span>Видеофайл</span></div>'
          : `<img class="gal-hero-img" src="${api.getCachedThumb(hero.path) || ""}" alt="" data-hero-path="${esc(hero.path)}" />`}
      </div>
      <div class="gallery-hero-info">
        <span class="meta-badge">${isVideoPath(hero.path) ? "Видео" : "Фото"}</span>
        <h3>${esc(hero.name)}</h3>
        <p class="muted">${fmtSize(hero.size_bytes)} · ${esc(hero.path)}</p>
        <div class="gal-hero-actions">
          <button type="button" class="cmd-btn accent" id="gal-open-hero">${isVideoPath(hero.path) ? "Воспроизвести" : "Открыть во весь экран"}</button>
          <button type="button" class="cmd-btn" id="gal-prev-hero">←</button>
          <button type="button" class="cmd-btn" id="gal-next-hero">→</button>
          <button type="button" class="cmd-btn" id="gal-props-hero">Свойства</button>
          <button type="button" class="cmd-btn" id="gal-ow-hero">Открыть с помощью…</button>
        </div>
      </div>
    </div>` : "";

    const gridHtml = filtered.slice(0, 120).map((e, i) => {
      const thumb = api.getCachedThumb(e.path);
      const vid = isVideoPath(e.path);
      const active = i === galleryState.heroIdx ? "selected" : "";
      return `<div class="gallery-card ${active}" data-gidx="${i}" data-path="${esc(e.path)}" data-dir="false" data-name="${esc(e.name)}">
        <div class="gal-card-thumb" data-thumb-path="${vid ? "" : esc(e.path)}">
          ${thumb ? `<img class="grid-thumb-img" src="${thumb}" alt="" draggable="false" />` : `<div class="gal-fallback">${vid ? "▶" : "🖼"}</div>`}
          ${vid ? '<span class="gal-vid-badge">ВИДЕО</span>' : ""}
        </div>
        <div class="gal-card-name">${esc(e.name)}</div>
      </div>`;
    }).join("");

    container.innerHTML = `<div class="gallery-shell">
      <div class="gallery-top">
        <h3 style="margin:0;font-size:15px">${esc(titleLabel)} <span class="muted">(${filtered.length})</span></h3>
        <div class="filter-chips">
          <button type="button" class="filter-chip ${galleryState.filter === "all" ? "active" : ""}" data-gf="all">Все медиа</button>
          <button type="button" class="filter-chip ${galleryState.filter === "photo" ? "active" : ""}" data-gf="photo">Фото</button>
          <button type="button" class="filter-chip ${galleryState.filter === "video" ? "active" : ""}" data-gf="video">Видео</button>
        </div>
      </div>
      ${heroHtml}
      <div class="gallery-grid">${gridHtml}</div>
    </div>`;

    if (hero && isPhotoPath(hero.path)) {
      api.invoke("register_media_url", { path: hero.path }).then((url) => {
        const el = container.querySelector(".gal-hero-img");
        if (el && el.dataset.heroPath === hero.path) el.src = url;
      }).catch(() => {});
    }

    container.querySelectorAll("[data-gf]").forEach((b) => {
      b.addEventListener("click", () => { galleryState.filter = b.dataset.gf; galleryState.heroIdx = 0; renderGalleryView(container, entries, titleLabel); });
    });
    document.getElementById("gal-open-hero")?.addEventListener("click", () => {
      if (!hero) return;
      if (isVideoPath(hero.path)) openVideo(hero.path, videosList); else openPhoto(hero.path, photosList);
    });
    document.getElementById("gal-prev-hero")?.addEventListener("click", () => {
      galleryState.heroIdx = (galleryState.heroIdx - 1 + filtered.length) % filtered.length;
      renderGalleryView(container, entries, titleLabel);
    });
    document.getElementById("gal-next-hero")?.addEventListener("click", () => {
      galleryState.heroIdx = (galleryState.heroIdx + 1) % filtered.length;
      renderGalleryView(container, entries, titleLabel);
    });
    document.getElementById("gal-props-hero")?.addEventListener("click", () => hero && api.openProps(hero.path));
    document.getElementById("gal-ow-hero")?.addEventListener("click", () => hero && api.openWithNative(hero.path));
    container.querySelectorAll(".gallery-card").forEach((card) => {
      card.addEventListener("click", () => { galleryState.heroIdx = Number(card.dataset.gidx); renderGalleryView(container, entries, titleLabel); });
      card.addEventListener("dblclick", () => {
        const item = filtered[Number(card.dataset.gidx)]; if (!item) return;
        if (isVideoPath(item.path)) openVideo(item.path, videosList); else openPhoto(item.path, photosList);
      });
    });

    api.fetchThumbs(filtered.filter((e) => isPhotoPath(e.path)));
  }

  return { init, openPhoto, openVideo, closePhoto, closeVideo, isPhotoPath, isVideoPath, renderGalleryView };
})();

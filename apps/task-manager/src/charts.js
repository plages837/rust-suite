window.TMCharts = (() => {
  "use strict";

  function resizeHiDpi(canvas) {
    const parent = canvas.parentElement || canvas;
    const rect = parent.getBoundingClientRect();
    const width = Math.max(10, Math.floor(rect.width || canvas.clientWidth || 100));
    const height = Math.max(10, Math.floor(rect.height || canvas.clientHeight || 40));
    const dpr = window.devicePixelRatio || 1;
    const targetW = Math.floor(width * dpr);
    const targetH = Math.floor(height * dpr);
    if (canvas.width !== targetW || canvas.height !== targetH) {
      canvas.width = targetW;
      canvas.height = targetH;
    }
    const ctx = canvas.getContext("2d");
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    return { ctx, width, height };
  }

  function traceCurve(ctx, pts) {
    ctx.moveTo(pts[0].x, pts[0].y);
    for (let i = 1; i < pts.length; i++) {
      const prev = pts[i - 1];
      const curr = pts[i];
      const midX = (prev.x + curr.x) / 2;
      ctx.bezierCurveTo(midX, prev.y, midX, curr.y, curr.x, curr.y);
    }
  }

  function drawLineChart(canvas, data, strokeColor, fillColor, options = {}) {
    if (!canvas || !data || data.length < 2) return;
    const { ctx, width, height } = resizeHiDpi(canvas);
    ctx.clearRect(0, 0, width, height);

    const compact = Boolean(options.compact);
    const padTop = compact ? 3 : 10;
    const padBottom = compact ? 2 : 10;
    const plotH = Math.max(8, height - padTop - padBottom);
    const maxVal = options.maxVal || 100;

    if (!compact) {
      ctx.strokeStyle = "rgba(255, 255, 255, 0.065)";
      ctx.lineWidth = 1;
      ctx.beginPath();
      for (const frac of [0.25, 0.5, 0.75]) {
        const y = Math.round(padTop + plotH * frac) + 0.5;
        ctx.moveTo(0, y);
        ctx.lineTo(width, y);
      }
      for (let i = 1; i < 6; i++) {
        const x = Math.round((width * i) / 6) + 0.5;
        ctx.moveTo(x, padTop);
        ctx.lineTo(x, padTop + plotH);
      }
      ctx.stroke();

      ctx.fillStyle = "rgba(255, 255, 255, 0.34)";
      ctx.font = '10px "Segoe UI", sans-serif';
      ctx.textAlign = "left";
      ctx.fillText(options.topLabel || "100%", 6, padTop + 10);
      ctx.fillText(options.midLabel || "50%", 6, padTop + plotH * 0.5 - 3);
      ctx.fillText("0", 6, padTop + plotH - 3);
    }

    const stepX = width / (data.length - 1);
    const pts = data.map((v, i) => ({
      x: i * stepX,
      y: padTop + plotH * (1 - Math.max(0, Math.min(maxVal, v)) / maxVal),
    }));

    const grad = ctx.createLinearGradient(0, padTop, 0, padTop + plotH);
    grad.addColorStop(0, fillColor);
    grad.addColorStop(1, "rgba(0, 0, 0, 0)");

    ctx.beginPath();
    ctx.moveTo(pts[0].x, padTop + plotH);
    traceCurve(ctx, pts);
    ctx.lineTo(pts[pts.length - 1].x, padTop + plotH);
    ctx.closePath();
    ctx.fillStyle = grad;
    ctx.fill();

    ctx.beginPath();
    traceCurve(ctx, pts);
    ctx.strokeStyle = strokeColor;
    ctx.lineWidth = compact ? 1.5 : 2;
    ctx.stroke();

    if (!compact) {
      const last = pts[pts.length - 1];
      ctx.beginPath();
      ctx.arc(last.x - 1, last.y, 3, 0, Math.PI * 2);
      ctx.fillStyle = strokeColor;
      ctx.fill();
    }
  }

  function formatNetRate(kbps) {
    if (kbps >= 1000) return `${(kbps / 1000).toFixed(1)} Мбит/с`;
    return `${kbps.toFixed(0)} Кбит/с`;
  }

  function drawDualNetworkChart(canvas, rxData, txData) {
    if (!canvas || !rxData || rxData.length < 2) return;
    const { ctx, width, height } = resizeHiDpi(canvas);
    ctx.clearRect(0, 0, width, height);

    const padTop = 10;
    const padBottom = 10;
    const plotH = Math.max(10, height - padTop - padBottom);
    const peak = Math.max(100, ...rxData, ...txData);
    const maxVal = Math.ceil((peak * 1.2) / 100) * 100;

    ctx.strokeStyle = "rgba(255, 255, 255, 0.065)";
    ctx.lineWidth = 1;
    ctx.beginPath();
    for (const frac of [0.25, 0.5, 0.75]) {
      const y = Math.round(padTop + plotH * frac) + 0.5;
      ctx.moveTo(0, y);
      ctx.lineTo(width, y);
    }
    ctx.stroke();

    ctx.fillStyle = "rgba(255, 255, 255, 0.36)";
    ctx.font = '10px "Segoe UI", sans-serif';
    ctx.fillText(formatNetRate(maxVal), 6, padTop + 10);
    ctx.fillText(formatNetRate(maxVal / 2), 6, padTop + plotH * 0.5 - 3);
    ctx.fillText("0", 6, padTop + plotH - 3);

    const stepX = width / (rxData.length - 1);
    const drawSeries = (arr, stroke, fill) => {
      const pts = arr.map((v, i) => ({
        x: i * stepX,
        y: padTop + plotH * (1 - Math.max(0, Math.min(maxVal, v)) / maxVal),
      }));
      const grad = ctx.createLinearGradient(0, padTop, 0, padTop + plotH);
      grad.addColorStop(0, fill);
      grad.addColorStop(1, "rgba(0, 0, 0, 0)");
      ctx.beginPath();
      ctx.moveTo(pts[0].x, padTop + plotH);
      traceCurve(ctx, pts);
      ctx.lineTo(pts[pts.length - 1].x, padTop + plotH);
      ctx.closePath();
      ctx.fillStyle = grad;
      ctx.fill();

      ctx.beginPath();
      traceCurve(ctx, pts);
      ctx.strokeStyle = stroke;
      ctx.lineWidth = 1.9;
      ctx.stroke();
    };

    drawSeries(rxData, "#60cdff", "rgba(96, 205, 255, 0.22)");
    drawSeries(txData, "#b4a0ff", "rgba(180, 160, 255, 0.18)");
  }

  function interpolateSeries(prev, curr, t) {
    if (!prev || prev.length !== curr.length) return curr;
    const ease = 1 - Math.pow(1 - t, 3);
    return curr.map((v, i) => prev[i] + (v - prev[i]) * ease);
  }

  let tweenRaf = null;
  function animateCharts(prevSnap, nextSnap, drawFn, durationMs = 340) {
    if (tweenRaf) {
      cancelAnimationFrame(tweenRaf);
      tweenRaf = null;
    }
    if (document.body.classList.contains("reduced-motion") || !prevSnap) {
      drawFn(nextSnap);
      return;
    }
    const start = performance.now();
    const tick = (now) => {
      const t = Math.min(1, (now - start) / durationMs);
      drawFn({
        cpu: interpolateSeries(prevSnap.cpu, nextSnap.cpu, t),
        ram: interpolateSeries(prevSnap.ram, nextSnap.ram, t),
        netRx: interpolateSeries(prevSnap.netRx, nextSnap.netRx, t),
        netTx: interpolateSeries(prevSnap.netTx, nextSnap.netTx, t),
      });
      if (t < 1) {
        tweenRaf = requestAnimationFrame(tick);
      } else {
        tweenRaf = null;
      }
    };
    tweenRaf = requestAnimationFrame(tick);
  }

  return { drawLineChart, drawDualNetworkChart, formatNetRate, animateCharts };
})();

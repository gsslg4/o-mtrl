// Material Design 3 Expressive Wavy Progress Bar (matches MD3E reference)
window.createWavySlider = (canvas, audio, onSeek) => {
  const ctx = canvas.getContext('2d');
  let phase = 0;
  let amplitude = 0;
  let dragging = false;
  let dragRatio = 0;
  let lastTime = performance.now();

  function draw(now) {
    const dt = Math.min(0.05, Math.max(0.001, (now - lastTime) / 1000));
    lastTime = now;

    const w = canvas.clientWidth;
    const h = canvas.clientHeight;
    if (w > 0 && h > 0) {
      const dpr = window.devicePixelRatio || 1;
      if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
        canvas.width = Math.round(w * dpr);
        canvas.height = Math.round(h * dpr);
      }
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, w, h);

      const isPlaying = !audio.paused && !audio.ended && audio.duration > 0;
      const targetAmp = isPlaying ? 3.4 : 0;
      amplitude += (targetAmp - amplitude) * Math.min(1, dt * 8);
      if (isPlaying) phase += dt * 1.9;

      const styles = getComputedStyle(document.documentElement);
      const primary = styles.getPropertyValue('--md-sys-color-primary').trim() || '#ffb1c8';
      const trackBg = styles.getPropertyValue('--md-sys-color-surface-container-highest').trim() || '#3c3234';

      const dur = audio.duration || 0;
      const ratio = dragging ? dragRatio : (dur > 0 ? Math.min(1, Math.max(0, audio.currentTime / dur)) : 0);
      const thumbX = Math.max(7, Math.min(w - 7, ratio * w));
      const cy = h / 2;
      const gap = 8;

      if (thumbX + gap < w - 2) {
        ctx.beginPath();
        ctx.strokeStyle = trackBg;
        ctx.lineWidth = 3.5;
        ctx.lineCap = 'round';
        ctx.moveTo(thumbX + gap, cy);
        ctx.lineTo(w - 2, cy);
        ctx.stroke();
      }

      const activeEnd = Math.max(2, thumbX - gap);
      if (activeEnd > 3) {
        ctx.beginPath();
        ctx.strokeStyle = primary;
        ctx.lineWidth = 3.5;
        ctx.lineCap = 'round';
        ctx.lineJoin = 'round';
        const freq = 0.22;
        for (let x = 2; x <= activeEnd; x += 2) {
          const y = cy + Math.sin(x * freq - phase) * amplitude;
          if (x === 2) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        }
        ctx.stroke();
      }

      // MD3E circular-pill thumb
      ctx.fillStyle = primary;
      ctx.beginPath();
      ctx.arc(thumbX, cy, 5.5, 0, Math.PI * 2);
      ctx.fill();
    }
    requestAnimationFrame(draw);
  }

  function ratioFromEvent(e) {
    const rect = canvas.getBoundingClientRect();
    return Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
  }

  canvas.addEventListener('pointerdown', (e) => {
    dragging = true;
    canvas.setPointerCapture(e.pointerId);
    dragRatio = ratioFromEvent(e);
    onSeek(dragRatio, false);
  });
  canvas.addEventListener('pointermove', (e) => {
    if (!dragging) return;
    dragRatio = ratioFromEvent(e);
    onSeek(dragRatio, false);
  });
  canvas.addEventListener('pointerup', (e) => {
    if (!dragging) return;
    dragging = false;
    dragRatio = ratioFromEvent(e);
    onSeek(dragRatio, true);
  });

  requestAnimationFrame(draw);
};

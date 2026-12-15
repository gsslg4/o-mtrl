import {
  argbFromRgb,
  hexFromArgb,
  Hct,
  MaterialDynamicColors,
  QuantizerCelebi,
  SchemeMonochrome,
  SchemeVibrant,
  Score
} from './vendor/material-color-utilities/index.js';

const DEFAULT_SEED = 0xffff80ab;
const root = document.documentElement;
const style = root.style;

const state = {
  dark: localStorage.md3Light !== '1',
  dynamic: localStorage.md3Dynamic !== '0',
  seed: DEFAULT_SEED
};

const ROLES = [
  ['primary', MaterialDynamicColors.primary],
  ['on-primary', MaterialDynamicColors.onPrimary],
  ['primary-container', MaterialDynamicColors.primaryContainer],
  ['on-primary-container', MaterialDynamicColors.onPrimaryContainer],
  ['secondary', MaterialDynamicColors.secondary],
  ['on-secondary', MaterialDynamicColors.onSecondary],
  ['secondary-container', MaterialDynamicColors.secondaryContainer],
  ['on-secondary-container', MaterialDynamicColors.onSecondaryContainer],
  ['tertiary', MaterialDynamicColors.tertiary],
  ['on-tertiary', MaterialDynamicColors.onTertiary],
  ['tertiary-container', MaterialDynamicColors.tertiaryContainer],
  ['on-tertiary-container', MaterialDynamicColors.onTertiaryContainer],
  ['error', MaterialDynamicColors.error],
  ['on-error', MaterialDynamicColors.onError],
  ['background', MaterialDynamicColors.background],
  ['on-background', MaterialDynamicColors.onBackground],
  ['surface', MaterialDynamicColors.surface],
  ['on-surface', MaterialDynamicColors.onSurface],
  ['surface-variant', MaterialDynamicColors.surfaceVariant],
  ['on-surface-variant', MaterialDynamicColors.onSurfaceVariant],
  ['surface-container-lowest', MaterialDynamicColors.surfaceContainerLowest],
  ['surface-container-low', MaterialDynamicColors.surfaceContainerLow],
  ['surface-container', MaterialDynamicColors.surfaceContainer],
  ['surface-container-high', MaterialDynamicColors.surfaceContainerHigh],
  ['surface-container-highest', MaterialDynamicColors.surfaceContainerHighest],
  ['outline', MaterialDynamicColors.outline],
  ['outline-variant', MaterialDynamicColors.outlineVariant],
  ['inverse-surface', MaterialDynamicColors.inverseSurface],
  ['inverse-on-surface', MaterialDynamicColors.inverseOnSurface],
  ['inverse-primary', MaterialDynamicColors.inversePrimary]
];

let currentRgb = null;
let animRaf = 0;

function argbToRgb(argb) {
  return [(argb >> 16) & 255, (argb >> 8) & 255, argb & 255];
}

function rgbToHex(r, g, b) {
  const toHex = (n) => Math.round(n).toString(16).padStart(2, '0');
  return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
}

function writeTokens(rgbMap) {
  for (const [token] of ROLES) {
    const [r, g, b] = rgbMap[token];
    style.setProperty(`--md-sys-color-${token}`, rgbToHex(r, g, b));
  }
}

function applyScheme(seedArgb, isDark, instant = false) {
  const hct = Hct.fromInt(seedArgb);
  const scheme = hct.chroma < 14
    ? new SchemeMonochrome(hct, isDark, 0.0)
    : new SchemeVibrant(hct, isDark, 0.0);
  const targetRgb = {};
  for (const [token, color] of ROLES) {
    targetRgb[token] = argbToRgb(color.getArgb(scheme));
  }

  style.colorScheme = isDark ? 'dark' : 'light';
  root.classList.toggle('md3-light', !isDark);

  if (instant || !currentRgb) {
    currentRgb = targetRgb;
    writeTokens(currentRgb);
    window.dispatchEvent(new CustomEvent('md3-theme-changed'));
    return;
  }

  cancelAnimationFrame(animRaf);
  const startRgb = {};
  for (const [token] of ROLES) {
    startRgb[token] = [...currentRgb[token]];
  }
  const startTime = performance.now();
  const duration = 440; // ms smooth MD3E color transition

  function step(now) {
    const raw = Math.min(1, (now - startTime) / duration);
    const ease = 1 - Math.pow(1 - raw, 3); // cubic ease-out
    for (const [token] of ROLES) {
      const [r1, g1, b1] = startRgb[token];
      const [r2, g2, b2] = targetRgb[token];
      currentRgb[token] = [
        r1 + (r2 - r1) * ease,
        g1 + (g2 - g1) * ease,
        b1 + (b2 - b1) * ease
      ];
    }
    writeTokens(currentRgb);
    if (raw < 1) {
      animRaf = requestAnimationFrame(step);
    } else {
      currentRgb = targetRgb;
      writeTokens(currentRgb);
      animRaf = 0;
      window.dispatchEvent(new CustomEvent('md3-theme-changed'));
    }
  }
  animRaf = requestAnimationFrame(step);
}

const sampleCanvas = document.createElement('canvas');
sampleCanvas.width = 48;
sampleCanvas.height = 48;
const sampleCtx = sampleCanvas.getContext('2d', { willReadFrequently: true });

function extractSeedFromImage(img) {
  if (!img || !img.complete || !img.naturalWidth || !sampleCtx) return DEFAULT_SEED;
  try {
    sampleCtx.clearRect(0, 0, 48, 48);
    sampleCtx.drawImage(img, 0, 0, 48, 48);
    const { data } = sampleCtx.getImageData(0, 0, 48, 48);
    const pixels = [];
    for (let i = 0; i < data.length; i += 4) {
      if (data[i + 3] < 200) continue;
      pixels.push(argbFromRgb(data[i], data[i + 1], data[i + 2]));
    }
    if (!pixels.length) return DEFAULT_SEED;
    const quantized = QuantizerCelebi.quantize(pixels, 64);
    const ranked = Score.score(quantized, { desired: 1, fallbackColorARGB: DEFAULT_SEED, filter: false });
    return ranked[0] || DEFAULT_SEED;
  } catch {
    return DEFAULT_SEED;
  }
}

function refresh() {
  const img = document.getElementById('image');
  state.seed = state.dynamic && img?.getAttribute('src') ? extractSeedFromImage(img) : DEFAULT_SEED;
  applyScheme(state.seed, state.dark, false);
}

function init() {
  const img = document.getElementById('image');
  if (img) {
    img.addEventListener('load', refresh);
    new MutationObserver(() => {
      if (!img.getAttribute('src')) refresh();
    }).observe(img, { attributes: true, attributeFilter: ['src'] });
  }
  const dynEl = document.getElementById('md3Dynamic');
  const lightEl = document.getElementById('md3Light');
  if (dynEl) {
    dynEl.checked = state.dynamic;
    dynEl.onchange = () => {
      state.dynamic = dynEl.checked;
      localStorage.md3Dynamic = state.dynamic ? '1' : '0';
      refresh();
    };
  }
  if (lightEl) {
    lightEl.checked = !state.dark;
    lightEl.onchange = () => {
      state.dark = !lightEl.checked;
      localStorage.md3Light = state.dark ? '0' : '1';
      refresh();
    };
  }
  refresh();
}

applyScheme(DEFAULT_SEED, state.dark, true);
if (document.readyState === 'loading') {
  document.addEventListener('DOMContentLoaded', init);
} else {
  init();
}

window.md3Theme = { refresh, applyScheme, state };

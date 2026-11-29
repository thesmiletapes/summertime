(function () {
  "use strict";

  const PRESETS = [
    {
      name: "default (clean)",
      category: "init",
      params: {
        warmth: 0.0, warmth_mode: "tape", warmth_mix: 1.0,
        dust: 0.0, dust_mode: "mpc", dust_mix: 1.0,
        air: 0.0, air_mode: "fresh", air_mix: 1.0,
        wobble: 0.0, wobble_mode: "tape", wobble_mix: 1.0,
        noise: 0.0, noise_mode: "tape", noise_mix: 1.0,
        bloom: 0.0, bloom_mode: "room", bloom_mix: 1.0,
        out_gain_db: 0.0
      }
    },
    {
      name: "dusty break",
      category: "drum bus",
      params: {
        warmth: 0.55, warmth_mode: "crunch", warmth_mix: 1.0,
        dust: 0.45, dust_mode: "mpc", dust_mix: 0.5,
        air: 0.18, air_mode: "muff", air_mix: 0.6,
        wobble: 0.08, wobble_mode: "tape", wobble_mix: 1.0,
        noise: 0.22, noise_mode: "vinyl", noise_mix: 0.8,
        bloom: 0.25, bloom_mode: "room", bloom_mix: 0.3,
        out_gain_db: 0.0
      }
    },
    {
      name: "golden punch",
      category: "drum bus",
      params: {
        warmth: 0.35, warmth_mode: "tube", warmth_mix: 0.85,
        dust: 0.12, dust_mode: "mpc", dust_mix: 0.5,
        air: 0.25, air_mode: "fresh", air_mix: 0.85,
        wobble: 0.0, wobble_mode: "tape", wobble_mix: 1.0,
        noise: 0.0, noise_mode: "tape", noise_mix: 1.0,
        bloom: 0.12, bloom_mode: "room", bloom_mix: 0.2,
        out_gain_db: 0.0
      }
    },
    {
      name: "rhodes breeze",
      category: "melodic",
      params: {
        warmth: 0.35, warmth_mode: "tape", warmth_mix: 1.0,
        dust: 0.1, dust_mode: "vinyl", dust_mix: 0.7,
        air: 0.15, air_mode: "silk", air_mix: 0.8,
        wobble: 0.28, wobble_mode: "wow", wobble_mix: 1.0,
        noise: 0.22, noise_mode: "tape", noise_mix: 0.85,
        bloom: 0.38, bloom_mode: "hall", bloom_mix: 0.4,
        out_gain_db: 0.0
      }
    },
    {
      name: "sunlit guitar",
      category: "melodic",
      params: {
        warmth: 0.42, warmth_mode: "tape", warmth_mix: 1.0,
        dust: 0.05, dust_mode: "vinyl", dust_mix: 0.6,
        air: 0.32, air_mode: "silk", air_mix: 0.85,
        wobble: 0.18, wobble_mode: "tape", wobble_mix: 0.8,
        noise: 0.14, noise_mode: "tape", noise_mix: 0.7,
        bloom: 0.28, bloom_mode: "room", bloom_mix: 0.35,
        out_gain_db: 0.0
      }
    },
    {
      name: "old cassette",
      category: "melodic",
      params: {
        warmth: 0.52, warmth_mode: "crunch", warmth_mix: 1.0,
        dust: 0.28, dust_mode: "lofi", dust_mix: 0.75,
        air: 0.45, air_mode: "muff", air_mix: 1.0,
        wobble: 0.6, wobble_mode: "warped", wobble_mix: 1.0,
        noise: 0.38, noise_mode: "muff", noise_mix: 1.0,
        bloom: 0.2, bloom_mode: "hall", bloom_mix: 0.25,
        out_gain_db: 0.0
      }
    },
    {
      name: "vinyl rhodes",
      category: "melodic",
      params: {
        warmth: 0.3, warmth_mode: "tape", warmth_mix: 0.85,
        dust: 0.34, dust_mode: "vinyl", dust_mix: 1.0,
        air: 0.18, air_mode: "muff", air_mix: 0.55,
        wobble: 0.2, wobble_mode: "wow", wobble_mix: 0.85,
        noise: 0.35, noise_mode: "vinyl", noise_mix: 1.0,
        bloom: 0.3, bloom_mode: "room", bloom_mix: 0.35,
        out_gain_db: 0.0
      }
    },
    {
      name: "warm sub glue",
      category: "bass",
      params: {
        warmth: 0.48, warmth_mode: "tube", warmth_mix: 1.0,
        dust: 0.18, dust_mode: "vinyl", dust_mix: 0.65,
        air: 0.15, air_mode: "muff", air_mix: 0.4,
        wobble: 0.0, wobble_mode: "tape", wobble_mix: 1.0,
        noise: 0.0, noise_mode: "tape", noise_mix: 1.0,
        bloom: 0.0, bloom_mode: "room", bloom_mix: 1.0,
        out_gain_db: 0.0
      }
    },
    {
      name: "summer glue",
      category: "master",
      params: {
        warmth: 0.28, warmth_mode: "tape", warmth_mix: 0.35,
        dust: 0.0, dust_mode: "mpc", dust_mix: 1.0,
        air: 0.18, air_mode: "silk", air_mix: 0.6,
        wobble: 0.1, wobble_mode: "wow", wobble_mix: 0.6,
        noise: 0.0, noise_mode: "pink", noise_mix: 1.0,
        bloom: 0.12, bloom_mode: "room", bloom_mix: 0.15,
        out_gain_db: 0.0
      }
    },
    {
      name: "air & shine",
      category: "master",
      params: {
        warmth: 0.2, warmth_mode: "tube", warmth_mix: 0.65,
        dust: 0.0, dust_mode: "mpc", dust_mix: 1.0,
        air: 0.42, air_mode: "fresh", air_mix: 0.85,
        wobble: 0.0, wobble_mode: "wow", wobble_mix: 1.0,
        noise: 0.0, noise_mode: "pink", noise_mix: 1.0,
        bloom: 0.4, bloom_mode: "shimmer", bloom_mix: 0.2,
        out_gain_db: 0.0
      }
    }
  ];

  const MODULES = ["warmth", "dust", "air", "wobble", "noise", "bloom"];
  const CATEGORY_ORDER = ["init", "drum bus", "melodic", "bass", "master"];

  const rackEl = document.getElementById("rack");
  if (!rackEl) return;

  const reducedMotionQuery = window.matchMedia("(prefers-reduced-motion: reduce)");
  const TAU = Math.PI * 2;
  const SPRING_VALUE_SPEED = 24.0;
  const ANIM_EPSILON = 1e-3;
  const DRAG_SENSITIVITY = 1 / 160;
  const FINE_MULTIPLIER = 0.25;

  const cssVars = getComputedStyle(document.documentElement);
  const readVar = (name, fallback) => cssVars.getPropertyValue(name).trim() || fallback;

  const PALETTE = {
    warmth: [readVar("--color-warmth-soft", "#F28C6A"), readVar("--color-warmth", "#E86452")],
    dust: [readVar("--color-dust-soft", "#D9A85B"), readVar("--color-dust", "#B88448")],
    air: [readVar("--color-air-soft", "#7CBAF2"), readVar("--color-air", "#4D96E0")],
    wobble: [readVar("--color-wobble-soft", "#B799E8"), readVar("--color-wobble", "#9E7EDB")],
    noise: [readVar("--color-noise-soft", "#6CC9B2"), readVar("--color-noise", "#3BB296")],
    bloom: [readVar("--color-bloom", "#E07898"), readVar("--color-bloom-soft", "#7CB2EC")]
  };

  function hexToRgb(hex) {
    const clean = hex.replace("#", "");
    if (clean.length !== 6) return [120, 120, 120];
    return [
      parseInt(clean.slice(0, 2), 16),
      parseInt(clean.slice(2, 4), 16),
      parseInt(clean.slice(4, 6), 16)
    ];
  }

  function rgba(rgb, alpha) {
    return `rgba(${rgb[0]}, ${rgb[1]}, ${rgb[2]}, ${alpha.toFixed(3)})`;
  }

  const RGB_PALETTE = {};
  for (const key of MODULES) {
    RGB_PALETTE[key] = [hexToRgb(PALETTE[key][0]), hexToRgb(PALETTE[key][1])];
  }
  const RGB_EMBER = hexToRgb("#FFBD59");

  // Initial state starts on "sunlit guitar" so visitors immediately see tactile color and subtle life,
  // unless reduced motion is requested, while still letting users switch to any of the 10 presets.
  let activePresetIdx = 4;
  const state = Object.assign({}, PRESETS[activePresetIdx].params);
  const knobTargets = {};
  const knobDisplays = {};
  const animPhases = { warmth: 0, dust: 0, air: 0, wobble: 0, noise: 0, bloom: 0 };

  for (const mod of MODULES) {
    knobTargets[mod] = state[mod];
    knobDisplays[mod] = state[mod];
    knobTargets[`${mod}_mix`] = state[`${mod}_mix`];
    knobDisplays[`${mod}_mix`] = state[`${mod}_mix`];
  }
  knobTargets.out_gain_db = dbToNorm(state.out_gain_db);
  knobDisplays.out_gain_db = knobTargets.out_gain_db;

  function dbToNorm(db) {
    return Math.min(1, Math.max(0, (db + 18) / 30));
  }

  function normToDb(norm) {
    return -18 + norm * 30;
  }

  function stepSpring(current, target, dt) {
    const cDt = Math.min(0.05, Math.max(0, dt));
    const alpha = 1 - Math.exp(-SPRING_VALUE_SPEED * cDt);
    const next = current + (target - current) * alpha;
    if (Math.abs(target - next) <= ANIM_EPSILON * 0.25) return target;
    return next;
  }

  function quantizeTier(norm) {
    const c = Math.min(1, Math.max(0, norm));
    if (c <= 0.001) return 0;
    return Math.min(5, Math.max(1, Math.ceil(c * 5)));
  }

  const knobNodes = new Map();
  document.querySelectorAll(".knob-control").forEach((el) => {
    const param = el.dataset.param;
    const isSmall = el.classList.contains("knob-control-small");
    const radius = isSmall ? 14.2 : 27;
    const arcLen = radius * (5 * Math.PI / 3);
    const valArc = el.querySelector(".knob-val-arc");
    const needle = el.querySelector(".knob-needle");
    const readout = el.querySelector(".knob-readout");
    if (valArc) {
      valArc.style.strokeDasharray = `${arcLen.toFixed(2)}`;
    }
    knobNodes.set(param, { el, isSmall, arcLen, valArc, needle, readout });
  });

  const stageCanvases = new Map();
  document.querySelectorAll(".module-col").forEach((col) => {
    const mod = col.dataset.module;
    const canvas = col.querySelector(".anim-canvas");
    if (mod && canvas) {
      stageCanvases.set(mod, canvas);
    }
  });

  const outReadoutEl = document.getElementById("out-readout");
  const meterEl = document.getElementById("rack-meter");
  const presetLabelEl = document.getElementById("preset-label");
  const presetPrevBtn = document.getElementById("preset-prev");
  const presetNextBtn = document.getElementById("preset-next");
  const presetDropdownBtn = document.getElementById("preset-dropdown-btn");
  const presetMenuEl = document.getElementById("preset-menu");

  function renderKnobVisual(param, norm) {
    const node = knobNodes.get(param);
    if (!node) return;
    const clamped = Math.min(1, Math.max(0, norm));
    const offset = node.arcLen * (1 - clamped);
    if (node.valArc) {
      node.valArc.style.strokeDashoffset = `${offset.toFixed(2)}`;
      node.valArc.style.opacity = clamped <= 0.002 ? "0" : "1";
    }
    const deg = -150 + clamped * 300;
    const cx = node.isSmall ? 17 : 32;
    if (node.needle) {
      node.needle.setAttribute("transform", `rotate(${deg.toFixed(1)} ${cx} ${cx})`);
    }
    if (param === "out_gain_db") {
      const db = normToDb(clamped);
      const label = `${db >= 0 && db > 0.05 ? "+" : ""}${db.toFixed(1)} dB`;
      node.el.setAttribute("aria-valuenow", db.toFixed(1));
      if (node.readout) node.readout.textContent = label;
      if (outReadoutEl) outReadoutEl.textContent = label;
    } else {
      const pct = Math.round(clamped * 100);
      node.el.setAttribute("aria-valuenow", String(pct));
      if (node.readout) node.readout.textContent = `${pct}%`;
    }
  }

  function syncAriaNow(param, norm) {
    const node = knobNodes.get(param);
    if (!node) return;
    if (param === "out_gain_db") {
      const db = normToDb(norm);
      node.el.setAttribute("aria-valuenow", db.toFixed(1));
    } else {
      node.el.setAttribute("aria-valuenow", String(Math.round(norm * 100)));
    }
  }

  function syncModeButtons() {
    document.querySelectorAll(".mode-btn").forEach((btn) => {
      const mod = btn.dataset.mode;
      const val = btn.dataset.value;
      btn.setAttribute("aria-pressed", state[`${mod}_mode`] === val ? "true" : "false");
    });
    document.querySelectorAll("[data-mode-label]").forEach((label) => {
      const mod = label.dataset.modeLabel;
      if (mod) label.textContent = state[`${mod}_mode`];
    });
  }

  function findMatchingPreset() {
    for (let i = 0; i < PRESETS.length; i++) {
      const p = PRESETS[i].params;
      let match = true;
      for (const k of Object.keys(p)) {
        if (typeof p[k] === "number") {
          if (Math.abs(p[k] - state[k]) > 0.002) { match = false; break; }
        } else if (p[k] !== state[k]) {
          match = false; break;
        }
      }
      if (match) return i;
    }
    return -1;
  }

  function updatePresetUI() {
    const matched = findMatchingPreset();
    if (matched >= 0) {
      activePresetIdx = matched;
      presetLabelEl.textContent = PRESETS[matched].name;
    } else {
      presetLabelEl.textContent = "custom";
    }
    if (presetMenuEl) {
      presetMenuEl.querySelectorAll(".preset-item").forEach((item) => {
        const idx = Number(item.dataset.idx);
        item.setAttribute("aria-selected", idx === matched ? "true" : "false");
      });
    }
  }

  function buildPresetMenu() {
    if (!presetMenuEl) return;
    presetMenuEl.innerHTML = "";
    for (const cat of CATEGORY_ORDER) {
      const items = PRESETS.map((p, idx) => ({ p, idx })).filter((x) => x.p.category === cat);
      if (!items.length) continue;
      const head = document.createElement("div");
      head.className = "preset-group-label";
      head.textContent = cat;
      presetMenuEl.appendChild(head);
      for (const { p, idx } of items) {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "preset-item";
        btn.role = "option";
        btn.dataset.idx = String(idx);
        btn.textContent = p.name;
        btn.addEventListener("click", () => {
          applyPreset(idx);
          togglePresetMenu(false);
        });
        presetMenuEl.appendChild(btn);
      }
    }
  }

  function togglePresetMenu(force) {
    const open = typeof force === "boolean" ? force : presetMenuEl.hidden;
    presetMenuEl.hidden = !open;
    presetDropdownBtn.setAttribute("aria-expanded", open ? "true" : "false");
  }

  function applyPreset(idx) {
    const safeIdx = ((idx % PRESETS.length) + PRESETS.length) % PRESETS.length;
    const p = PRESETS[safeIdx].params;
    for (const k of Object.keys(p)) {
      state[k] = p[k];
    }
    for (const mod of MODULES) {
      knobTargets[mod] = state[mod];
      knobTargets[`${mod}_mix`] = state[`${mod}_mix`];
    }
    knobTargets.out_gain_db = dbToNorm(state.out_gain_db);
    for (const param of Object.keys(knobTargets)) {
      syncAriaNow(param, knobTargets[param]);
      if (reducedMotionQuery.matches || !isRackVisible) {
        knobDisplays[param] = knobTargets[param];
        renderKnobVisual(param, knobDisplays[param]);
      }
    }
    syncModeButtons();
    updatePresetUI();
    ensureLoop();
  }

  function setKnobTarget(param, norm) {
    const clamped = Math.min(1, Math.max(0, norm));
    knobTargets[param] = clamped;
    if (param === "out_gain_db") {
      state.out_gain_db = normToDb(clamped);
    } else {
      state[param] = clamped;
    }
    syncAriaNow(param, clamped);
    if (reducedMotionQuery.matches || !isRackVisible) {
      knobDisplays[param] = clamped;
      renderKnobVisual(param, clamped);
    }
    updatePresetUI();
    ensureLoop();
  }

  // Procedural module animations faithfully adapted from crates/summertime-plugin/src/ui_anim.rs
  function paintModuleHalo(mod, norm, phase, canvas) {
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const w = canvas.width;
    const h = canvas.height;
    ctx.clearRect(0, 0, w, h);

    const tier = quantizeTier(norm);
    if (tier === 0) return;

    const cx = w * 0.5;
    const cy = h * 0.5;
    const r = 64; // scaled 2x for crisp HiDPI canvas (176x176 for 88px box, knob is 64px -> 128px -> r=64)
    const [c0, c1] = RGB_PALETTE[mod];

    ctx.save();
    if (mod === "warmth") {
      const flames = tier + 3;
      for (let i = 0; i < flames; i++) {
        const baseA = -Math.PI / 2 + (i - (flames - 1) * 0.5) * 0.42;
        const sway = Math.sin(phase * 2.1 + i * 1.37) * 0.14;
        const a = baseA + sway;
        const dx = Math.cos(a);
        const dy = Math.sin(a);
        const px = -dy;
        const py = dx;
        const fh = 8 + tier * 2.8 + Math.abs(Math.sin(phase * 3.0 + i)) * 6.4;

        ctx.beginPath();
        ctx.moveTo(cx + dx * (r + 3) - px * 4.5, cy + dy * (r + 3) - py * 4.5);
        ctx.lineTo(cx + dx * (r + fh), cy + dy * (r + fh));
        ctx.lineTo(cx + dx * (r + 3) + px * 4.5, cy + dy * (r + 3) + py * 4.5);
        ctx.closePath();
        ctx.fillStyle = rgba(c0, (50 + tier * 16) / 255);
        ctx.fill();

        ctx.beginPath();
        ctx.moveTo(cx + dx * (r + 3) - px * 2.2, cy + dy * (r + 3) - py * 2.2);
        ctx.lineTo(cx + dx * (r + fh * 0.7), cy + dy * (r + fh * 0.7));
        ctx.lineTo(cx + dx * (r + 3) + px * 2.2, cy + dy * (r + 3) + py * 2.2);
        ctx.closePath();
        ctx.fillStyle = rgba(RGB_EMBER, (65 + tier * 18) / 255);
        ctx.fill();
      }
      const embers = tier + 2;
      for (let i = 0; i < embers; i++) {
        const seed = i * 1.618;
        const life = (phase * 0.55 + seed * 0.37) % 1;
        const xSpread = Math.sin(seed * 3.1 + phase * 0.9) * (r * 0.72);
        const yRise = r * 0.45 - life * (r * 1.35 + 10);
        const fade = Math.max(0, 1 - life);
        ctx.beginPath();
        ctx.arc(cx + xSpread, cy + yRise, 2 + fade * 2, 0, TAU);
        ctx.fillStyle = rgba(i % 2 === 0 ? c1 : RGB_EMBER, fade * ((45 + tier * 20) / 255));
        ctx.fill();
      }
    } else if (mod === "dust") {
      const rings = tier >= 3 ? 2 : 1;
      const specks = tier * 2 + 2;
      for (let ring = 0; ring < rings; ring++) {
        ctx.beginPath();
        ctx.arc(cx, cy, r + 8 + ring * 8, 0, TAU);
        ctx.strokeStyle = rgba(c1, (24 + tier * 6) / 255);
        ctx.lineWidth = 1.4;
        ctx.stroke();
      }
      for (let i = 0; i < specks; i++) {
        const ringIdx = i % rings;
        const orbitR = r + 8 + ringIdx * 8;
        const dir = ringIdx === 0 ? 1 : -0.75;
        const a = phase * dir + (i / specks) * TAU;
        const twinkle = (Math.sin(phase * 2.4 + i * 1.7) * 0.5 + 0.5) * 0.35 + 0.35;
        ctx.beginPath();
        ctx.arc(cx + Math.cos(a) * orbitR, cy + Math.sin(a) * orbitR, 1.8 + (i % 3) * 0.8, 0, TAU);
        ctx.fillStyle = rgba(i % 2 === 0 ? c0 : c1, twinkle);
        ctx.fill();
      }
    } else if (mod === "air") {
      const streams = Math.min(4, tier);
      const isMuff = state.air_mode === "muff";
      const mults = [0.65, 1.1, 1.45, 0.85];
      const alpha = (60 + tier * 18) / 255;
      for (let i = 0; i < streams; i++) {
        const arcR = r + 7 + i * 6.5;
        const span = 0.72 + 0.16 * (i % 3);
        const mult = mults[i % mults.length];
        const baseA = isMuff
          ? -Math.PI / 2 + Math.sin(phase * 0.55 * mult + i) * 0.22
          : phase * mult + i * 1.45;
        ctx.beginPath();
        for (let s = 0; s <= 12; s++) {
          const t = s / 12 - 0.5;
          const a = baseA + t * span;
          const wobble = isMuff ? 0 : Math.sin(t * 4 + phase * mult) * 2.2;
          const x = cx + Math.cos(a) * (arcR + wobble);
          const y = cy + Math.sin(a) * (arcR + wobble);
          if (s === 0) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        }
        ctx.strokeStyle = rgba(i % 2 === 0 ? c0 : c1, alpha);
        ctx.lineWidth = 2.2;
        ctx.stroke();
      }
    } else if (mod === "wobble") {
      const segs = 40;
      const amp = 1.8 + tier * 1.1;
      const freq = 3 + Math.min(3, tier);
      for (let loopIdx = 0; loopIdx < 2; loopIdx++) {
        const shift = loopIdx === 0 ? 0 : 1.9;
        const speedMul = loopIdx === 0 ? 1.6 : -1.15;
        ctx.beginPath();
        for (let i = 0; i <= segs; i++) {
          const a = (i / segs) * TAU;
          const wave = Math.sin(a * freq + phase * speedMul + shift) * amp;
          const rad = r + 7 + loopIdx * 4 + wave;
          const x = cx + Math.cos(a) * rad;
          const y = cy + Math.sin(a) * rad;
          if (i === 0) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        }
        ctx.strokeStyle = rgba(loopIdx === 0 ? c0 : c1, (65 + tier * 18) / 255);
        ctx.lineWidth = 2.0;
        ctx.stroke();
      }
    } else if (mod === "noise") {
      const segs = 36;
      const pulse = 2.6 + tier * 0.8;
      for (let ring = 0; ring < 2; ring++) {
        const dir = ring === 0 ? 2.4 : -1.7;
        ctx.beginPath();
        for (let i = 0; i <= segs; i++) {
          const a = (i / segs) * TAU;
          const jitter = Math.sin(a * 7 + phase * dir) * Math.cos(a * 3 - phase * 1.3) * pulse;
          const rad = r + 7 + ring * 4.5 + jitter;
          const x = cx + Math.cos(a) * rad;
          const y = cy + Math.sin(a) * rad;
          if (i === 0) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        }
        ctx.strokeStyle = rgba(ring === 0 ? c0 : c1, (75 + tier * 16) / 255);
        ctx.lineWidth = 2.0;
        ctx.stroke();
      }
      if (state.noise_mode === "vinyl") {
        for (let c = 0; c < 2; c++) {
          const a0 = phase * 1.9 + c * 2.7;
          const cr = r + 14 + c * 3.5;
          ctx.beginPath();
          ctx.arc(cx, cy, cr, a0, a0 + 0.35);
          ctx.strokeStyle = rgba(c1, 0.65);
          ctx.lineWidth = 2.4;
          ctx.stroke();
        }
      }
    } else if (mod === "bloom") {
      for (let rip = 0; rip < 2; rip++) {
        const rt = (phase * 0.35 + rip * 0.5) % 1;
        const rr = r + 4 + rt * 18;
        ctx.beginPath();
        ctx.arc(cx, cy, rr, 0, TAU);
        ctx.strokeStyle = rgba(rip === 0 ? c1 : c0, (1 - rt) * ((45 + tier * 14) / 255));
        ctx.lineWidth = 1.8;
        ctx.stroke();
      }
      const arms = Math.min(3, tier) + 2;
      for (let arm = 0; arm < arms; arm++) {
        const asym = Math.sin(arm * 1.7) * 0.25;
        const base = phase * 0.9 + (arm / arms) * TAU + asym;
        ctx.beginPath();
        for (let s = 0; s <= 14; s++) {
          const t = s / 14;
          const a = base + t * (1.25 + asym * 0.4);
          const rad = r + 5 + t * (8 + tier * 2.4);
          const x = cx + Math.cos(a) * rad;
          const y = cy + Math.sin(a) * rad;
          if (s === 0) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        }
        ctx.strokeStyle = rgba(arm % 2 === 0 ? c0 : c1, (60 + tier * 18) / 255);
        ctx.lineWidth = 2.1;
        ctx.stroke();
      }
    }
    ctx.restore();
  }

  let rafId = null;
  let lastTime = 0;
  let isRackVisible = true;

  function updateMeter() {
    if (!meterEl) return;
    let energy = 0;
    for (const mod of MODULES) {
      energy += state[mod] * state[`${mod}_mix`];
    }
    const baseLevel = Math.min(1, energy / 3.2 + (state.out_gain_db > 0 ? state.out_gain_db / 24 : 0));
    const pulse = reducedMotionQuery.matches ? 0 : Math.sin(performance.now() * 0.004) * 0.04;
    const level = energy > 0.01 ? Math.min(1, Math.max(0.08, baseLevel + pulse)) : 0;
    meterEl.style.transform = `scaleX(${level.toFixed(3)})`;
    meterEl.classList.toggle("is-hot", state.out_gain_db > 4);
  }

  function tick(now) {
    rafId = null;
    if (!isRackVisible) return;
    const dt = lastTime ? Math.min(0.05, (now - lastTime) / 1000) : 1 / 60;
    lastTime = now;

    let stillAnimating = false;
    for (const param of Object.keys(knobTargets)) {
      const cur = knobDisplays[param];
      const tgt = knobTargets[param];
      if (reducedMotionQuery.matches) {
        knobDisplays[param] = tgt;
      } else {
        knobDisplays[param] = stepSpring(cur, tgt, dt);
        if (Math.abs(knobDisplays[param] - tgt) > ANIM_EPSILON) {
          stillAnimating = true;
        }
      }
      renderKnobVisual(param, knobDisplays[param]);
    }

    let anyModuleActive = false;
    for (const mod of MODULES) {
      const val = knobDisplays[mod];
      const tier = quantizeTier(val);
      if (tier > 0 && !reducedMotionQuery.matches) {
        anyModuleActive = true;
        const speedStep = Math.round(val * 50);
        const speed = 0.65 + (speedStep / 50) * 2.1;
        animPhases[mod] = (animPhases[mod] + dt * speed) % (1000 * TAU);
      }
      const canvas = stageCanvases.get(mod);
      if (canvas) {
        paintModuleHalo(mod, val, animPhases[mod], canvas);
      }
    }

    updateMeter();

    if (stillAnimating || anyModuleActive) {
      rafId = requestAnimationFrame(tick);
    }
  }

  function ensureLoop() {
    if (rafId === null && isRackVisible) {
      lastTime = performance.now();
      rafId = requestAnimationFrame(tick);
    }
  }

  // Pointer, wheel, double-click, and keyboard controls matching ui_knob.rs
  document.querySelectorAll(".knob-control").forEach((el) => {
    const param = el.dataset.param;
    const defaultNorm = parseFloat(el.dataset.default || "0");
    let dragStartY = 0;
    let dragStartNorm = 0;

    el.addEventListener("pointerdown", (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      el.setPointerCapture(e.pointerId);
      el.classList.add("is-dragging");
      dragStartY = e.clientY;
      dragStartNorm = knobTargets[param];
      el.focus({ preventScroll: true });
    });

    el.addEventListener("pointermove", (e) => {
      if (!el.hasPointerCapture(e.pointerId)) return;
      const dy = e.clientY - dragStartY;
      const scale = (e.shiftKey || e.ctrlKey || e.metaKey)
        ? DRAG_SENSITIVITY * FINE_MULTIPLIER
        : DRAG_SENSITIVITY;
      setKnobTarget(param, dragStartNorm - dy * scale);
    });

    const endDrag = (e) => {
      if (el.hasPointerCapture(e.pointerId)) {
        el.releasePointerCapture(e.pointerId);
      }
      el.classList.remove("is-dragging");
    };

    el.addEventListener("pointerup", endDrag);
    el.addEventListener("pointercancel", endDrag);

    el.addEventListener("dblclick", () => {
      setKnobTarget(param, defaultNorm);
    });

    el.addEventListener("wheel", (e) => {
      e.preventDefault();
      const step = (e.shiftKey || e.ctrlKey || e.metaKey) ? 0.01 : 0.04;
      const delta = e.deltaY < 0 ? step : -step;
      setKnobTarget(param, knobTargets[param] + delta);
    }, { passive: false });

    el.addEventListener("keydown", (e) => {
      const step = e.shiftKey ? 0.01 : 0.05;
      if (e.key === "ArrowUp" || e.key === "ArrowRight") {
        e.preventDefault();
        setKnobTarget(param, knobTargets[param] + step);
      } else if (e.key === "ArrowDown" || e.key === "ArrowLeft") {
        e.preventDefault();
        setKnobTarget(param, knobTargets[param] - step);
      } else if (e.key === "Home") {
        e.preventDefault();
        setKnobTarget(param, 0);
      } else if (e.key === "End") {
        e.preventDefault();
        setKnobTarget(param, 1);
      }
    });
  });

  document.querySelectorAll(".mode-btn").forEach((btn) => {
    const mod = btn.dataset.mode;
    const val = btn.dataset.value;
    const labelEl = document.querySelector(`[data-mode-label="${mod}"]`);
    btn.addEventListener("click", () => {
      state[`${mod}_mode`] = val;
      syncModeButtons();
      updatePresetUI();
      ensureLoop();
    });
    btn.addEventListener("mouseenter", () => {
      if (labelEl) labelEl.textContent = val;
    });
    btn.addEventListener("mouseleave", () => {
      if (labelEl) labelEl.textContent = state[`${mod}_mode`];
    });
    btn.addEventListener("focus", () => {
      if (labelEl) labelEl.textContent = val;
    });
    btn.addEventListener("blur", () => {
      if (labelEl) labelEl.textContent = state[`${mod}_mode`];
    });
  });

  presetPrevBtn?.addEventListener("click", () => {
    const nextIdx = activePresetIdx < 0 ? 0 : activePresetIdx - 1;
    applyPreset(nextIdx);
    togglePresetMenu(false);
  });

  presetNextBtn?.addEventListener("click", () => {
    const nextIdx = activePresetIdx < 0 ? 0 : activePresetIdx + 1;
    applyPreset(nextIdx);
    togglePresetMenu(false);
  });

  presetDropdownBtn?.addEventListener("click", (e) => {
    e.stopPropagation();
    togglePresetMenu();
  });

  document.addEventListener("click", (e) => {
    if (!presetMenuEl.hidden && !presetMenuEl.contains(e.target) && !presetDropdownBtn.contains(e.target)) {
      togglePresetMenu(false);
    }
  });

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && !presetMenuEl.hidden) {
      togglePresetMenu(false);
      presetDropdownBtn.focus();
    }
  });

  if ("IntersectionObserver" in window) {
    const io = new IntersectionObserver((entries) => {
      isRackVisible = entries[0]?.isIntersecting ?? true;
      if (isRackVisible) ensureLoop();
    }, { threshold: 0.05 });
    io.observe(rackEl);
  }

  reducedMotionQuery.addEventListener("change", () => {
    ensureLoop();
  });

  buildPresetMenu();
  syncModeButtons();
  updatePresetUI();
  for (const param of Object.keys(knobDisplays)) {
    renderKnobVisual(param, knobDisplays[param]);
  }
  ensureLoop();
})();

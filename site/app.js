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
  const MODE_ENUMS = {
    warmth_mode: { tape: 0, tube: 1, crunch: 2 },
    dust_mode: { mpc: 0, vinyl: 1, lofi: 2 },
    air_mode: { fresh: 0, silk: 1, muff: 2 },
    wobble_mode: { wow: 0, tape: 1, warped: 2 },
    noise_mode: { tape: 0, vinyl: 1, pink: 2, muff: 3 },
    bloom_mode: { room: 0, hall: 1, smile: 2, shimmer: 3 }
  };
  const PARAM_IDS = {
    warmth: 0, warmth_mode: 1, warmth_mix: 2, warmth_bypass: 3,
    dust: 4, dust_mode: 5, dust_mix: 6, dust_bypass: 7,
    air: 8, air_mode: 9, air_mix: 10, air_bypass: 11,
    wobble: 12, wobble_mode: 13, wobble_mix: 14, wobble_bypass: 15,
    noise: 16, noise_mode: 17, noise_mix: 18, noise_bypass: 19,
    bloom: 20, bloom_mode: 21, bloom_mix: 22, bloom_bypass: 23,
    out_gain_db: 24,
    bypass: 25
  };
  const MAX_AUDIO_FILE_BYTES = 20 * 1024 * 1024;
  const MAX_AUDIO_DURATION_SEC = 120;
  const MIN_SAMPLE_RATE = 44100;
  const MAX_SAMPLE_RATE = 192000;
  const WASM_URL = "./assets/wasm/summertime.wasm";
  const MANIFEST_URL = "./assets/loops/manifest.json";
  const WORKLET_URL = "./audio-worklet.js";

  const rackEl = document.getElementById("rack");
  if (!rackEl) return;

  const reducedMotionQuery = window.matchMedia("(prefers-reduced-motion: reduce)");
  const hoverFineQuery = window.matchMedia("(hover: hover) and (pointer: fine)");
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
  const state = Object.assign({
    warmth_bypass: false,
    dust_bypass: false,
    air_bypass: false,
    wobble_bypass: false,
    noise_bypass: false,
    bloom_bypass: false
  }, PRESETS[activePresetIdx].params);
  const knobTargets = {};
  const knobDisplays = {};
  const animPhases = { warmth: 0, dust: 0, air: 0, wobble: 0, noise: 0, bloom: 0 };
  const IDLE_CANVAS_INTERVAL_MS = 50;
  let isAudioPlaying = false;
  let globalBypass = false;
  let dawMode = "preset";
  let activeTrackIdx = 0;
  let presetTracks = [];
  let customTracks = [];
  let tracks = presetTracks;
  let audioCtx = null;
  let workletNode = null;
  let engineInitPromise = null;
  let preloadPromise = null;
  let preloadedWasmBytes = null;
  let wasmReady = false;
  let liveOutPeak = 0;
  let liveNoiseActivity = 0;
  let lastCanvasPaintTime = 0;
  let lastMeterLevelStr = "";
  let lastMeterHot = null;
  let lastNoiseDotOpacity = "";
  let lastNoiseDotTransform = "";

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
    knobNodes.set(param, {
      el,
      isSmall,
      arcLen,
      valArc,
      needle,
      readout,
      lastOffset: "",
      lastOpacity: "",
      lastTransform: "",
      lastAria: "",
      lastReadout: ""
    });
  });

  const stageCanvases = new Map();
  const moduleCols = new Map();
  document.querySelectorAll(".module-col").forEach((col) => {
    const mod = col.dataset.module;
    const canvas = col.querySelector(".anim-canvas");
    if (mod) {
      moduleCols.set(mod, col);
    }
    if (mod && canvas) {
      stageCanvases.set(mod, {
        canvas,
        ctx: canvas.getContext("2d"),
        cleared: false
      });
    }
  });

  const meterEl = document.getElementById("rack-meter");
  const noiseDotEl = document.getElementById("noise-dot");
  const presetLabelEl = document.getElementById("preset-label");
  const presetPrevBtn = document.getElementById("preset-prev");
  const presetNextBtn = document.getElementById("preset-next");
  const presetDropdownBtn = document.getElementById("preset-dropdown-btn");
  const presetMenuEl = document.getElementById("preset-menu");
  const dawPlayBtn = document.getElementById("daw-play-btn");
  const dawPlayLabel = document.getElementById("daw-play-label");
  const dawBypassBtn = document.getElementById("daw-bypass-btn");
  const dawModePresetBtn = document.getElementById("daw-mode-preset");
  const dawModeCustomBtn = document.getElementById("daw-mode-custom");
  const dawCustomFileInput = document.getElementById("daw-custom-file-input");
  const dawStatusEl = document.getElementById("daw-status");
  const dawTracksEl = document.getElementById("daw-tracks");
  const dawErrorEl = document.getElementById("daw-error");

  function renderKnobVisual(param, norm) {
    const node = knobNodes.get(param);
    if (!node) return;
    const clamped = Math.min(1, Math.max(0, norm));
    const offsetStr = (node.arcLen * (1 - clamped)).toFixed(2);
    const opacityStr = clamped <= 0.002 ? "0" : "1";
    if (node.valArc) {
      if (node.lastOffset !== offsetStr) {
        node.valArc.style.strokeDashoffset = offsetStr;
        node.lastOffset = offsetStr;
      }
      if (node.lastOpacity !== opacityStr) {
        node.valArc.style.opacity = opacityStr;
        node.lastOpacity = opacityStr;
      }
    }
    const deg = (-150 + clamped * 300).toFixed(1);
    const cx = node.isSmall ? 17 : 32;
    const transformStr = `rotate(${deg} ${cx} ${cx})`;
    if (node.needle && node.lastTransform !== transformStr) {
      node.needle.setAttribute("transform", transformStr);
      node.lastTransform = transformStr;
    }
    if (param === "out_gain_db") {
      const db = normToDb(clamped);
      const ariaStr = db.toFixed(1);
      const label = `${db > 0.05 ? "+" : ""}${ariaStr} dB`;
      if (node.lastAria !== ariaStr) {
        node.el.setAttribute("aria-valuenow", ariaStr);
        node.lastAria = ariaStr;
      }
      if (node.readout && node.lastReadout !== label) {
        node.readout.textContent = label;
        node.lastReadout = label;
      }
    } else {
      const pct = Math.round(clamped * 100);
      const ariaStr = String(pct);
      const label = `${pct}%`;
      if (node.lastAria !== ariaStr) {
        node.el.setAttribute("aria-valuenow", ariaStr);
        node.lastAria = ariaStr;
      }
      if (node.readout && node.lastReadout !== label) {
        node.readout.textContent = label;
        node.lastReadout = label;
      }
    }
  }

  function syncAriaNow(param, norm) {
    const node = knobNodes.get(param);
    if (!node) return;
    const ariaStr = param === "out_gain_db"
      ? normToDb(norm).toFixed(1)
      : String(Math.round(norm * 100));
    if (node.lastAria !== ariaStr) {
      node.el.setAttribute("aria-valuenow", ariaStr);
      node.lastAria = ariaStr;
    }
  }

  function syncModuleBypassUI() {
    for (const mod of MODULES) {
      const bypassed = Boolean(state[`${mod}_bypass`]);
      const col = moduleCols.get(mod);
      if (col) {
        col.classList.toggle("is-bypassed", bypassed);
      }
      const btn = document.querySelector(`[data-module-toggle="${mod}"]`);
      if (btn) {
        btn.setAttribute("aria-pressed", bypassed ? "true" : "false");
      }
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

  function createTrackParams(presetIdx) {
    const safeIdx = presetIdx >= 0 && presetIdx < PRESETS.length ? presetIdx : 0;
    return Object.assign({
      warmth_bypass: false,
      dust_bypass: false,
      air_bypass: false,
      wobble_bypass: false,
      noise_bypass: false,
      bloom_bypass: false
    }, PRESETS[safeIdx].params);
  }

  function paramToNumericValue(key, rawValue) {
    if (key in MODE_ENUMS) {
      return MODE_ENUMS[key][rawValue] ?? 0;
    }
    if (typeof rawValue === "boolean") {
      return rawValue ? 1 : 0;
    }
    return Number(rawValue);
  }

  function postWorkletParam(trackIdx, key, rawValue) {
    if (!workletNode) return;
    const id = PARAM_IDS[key];
    if (typeof id !== "number") return;
    workletNode.port.postMessage({
      type: "set-param",
      track: trackIdx,
      id,
      value: paramToNumericValue(key, rawValue)
    });
  }

  function commitParamChange(key, value) {
    state[key] = value;
    const track = tracks[activeTrackIdx];
    if (track) {
      track.params[key] = value;
      postWorkletParam(activeTrackIdx, key, value);
    }
  }

  function updatePresetUI() {
    const matched = findMatchingPreset();
    if (matched >= 0) {
      activePresetIdx = matched;
      presetLabelEl.textContent = PRESETS[matched].name;
    } else {
      activePresetIdx = -1;
      presetLabelEl.textContent = "custom";
    }
    if (tracks[activeTrackIdx]) {
      tracks[activeTrackIdx].presetIdx = matched;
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
      state[`${mod}_bypass`] = false;
      knobTargets[mod] = state[mod];
      knobTargets[`${mod}_mix`] = state[`${mod}_mix`];
    }
    knobTargets.out_gain_db = dbToNorm(state.out_gain_db);

    const track = tracks[activeTrackIdx];
    if (track) {
      Object.assign(track.params, state);
      track.presetIdx = safeIdx;
      if (workletNode) {
        workletNode.port.postMessage({
          type: "apply-preset",
          track: activeTrackIdx,
          presetIndex: safeIdx
        });
      }
    }

    for (const param of Object.keys(knobTargets)) {
      syncAriaNow(param, knobTargets[param]);
      if (reducedMotionQuery.matches || !isRackVisible) {
        knobDisplays[param] = knobTargets[param];
        renderKnobVisual(param, knobDisplays[param]);
      }
    }
    syncModeButtons();
    syncModuleBypassUI();
    updatePresetUI();
    ensureLoop();
  }

  function setKnobTarget(param, norm) {
    const clamped = Math.min(1, Math.max(0, norm));
    knobTargets[param] = clamped;
    const rawVal = param === "out_gain_db" ? normToDb(clamped) : clamped;
    commitParamChange(param, rawVal);
    syncAriaNow(param, clamped);
    if (reducedMotionQuery.matches || !isRackVisible) {
      knobDisplays[param] = clamped;
      renderKnobVisual(param, clamped);
    }
    updatePresetUI();
    ensureLoop();
  }

  function isActiveTrackMuted() {
    return tracks.length > 0 && (activeTrackIdx < 0 || Boolean(tracks[activeTrackIdx]?.muted));
  }

  function isRackLocked() {
    return globalBypass || isActiveTrackMuted();
  }

  function findNextAvailableTrack(fromIdx) {
    const len = tracks.length;
    if (len === 0) return -1;
    const anySolo = tracks.some((t) => t.solo);
    for (let step = 1; step <= len; step += 1) {
      const candidate = (fromIdx + step + len) % len;
      const t = tracks[candidate];
      if (!t.muted && (!anySolo || t.solo)) {
        return candidate;
      }
    }
    return -1;
  }

  function syncTrackStatesUI() {
    const anySolo = tracks.some((t) => t.solo);
    tracks.forEach((t, i) => {
      const isActive = i === activeTrackIdx;
      const soloLocked = anySolo && !t.solo;
      const audiblePlaying = isActive && isAudioPlaying && !t.muted && !soloLocked;
      if (t.cardEl) {
        t.cardEl.classList.toggle("is-active", isActive);
        t.cardEl.classList.toggle("is-solo-locked", soloLocked);
        t.cardEl.classList.toggle("is-muted", t.muted);
        t.cardEl.classList.toggle("is-playing", audiblePlaying);
      }
      if (t.selectBtn) {
        t.selectBtn.setAttribute("aria-pressed", isActive ? "true" : "false");
      }
      if (t.muteBtn) {
        t.muteBtn.setAttribute("aria-pressed", t.muted ? "true" : "false");
        t.muteBtn.disabled = soloLocked;
      }
      if (t.soloBtn) {
        t.soloBtn.setAttribute("aria-pressed", t.solo ? "true" : "false");
      }
    });
    rackEl.classList.toggle("is-bypassed", globalBypass);
    rackEl.classList.toggle("is-muted-lock", isActiveTrackMuted());
  }

  function selectTrack(idx) {
    if (idx < 0 || idx >= tracks.length) return;
    activeTrackIdx = idx;
    const track = tracks[idx];
    Object.assign(state, track.params);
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
    syncModuleBypassUI();
    updatePresetUI();
    syncTrackStatesUI();
    if (workletNode) {
      workletNode.port.postMessage({ type: "set-active-track", track: idx });
    }
    ensureLoop();
  }

  // Procedural module animations faithfully adapted from crates/summertime-plugin/src/ui_anim.rs
  function paintModuleHalo(mod, norm, phase, stage) {
    const { canvas, ctx } = stage;
    if (!ctx) return;
    const w = canvas.width;
    const h = canvas.height;
    const tier = (isRackLocked() || state[`${mod}_bypass`]) ? 0 : quantizeTier(norm);
    if (tier === 0) {
      if (!stage.cleared) {
        ctx.clearRect(0, 0, w, h);
        stage.cleared = true;
      }
      return;
    }
    stage.cleared = false;
    ctx.clearRect(0, 0, w, h);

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
    let level = 0;
    let isHot = false;
    if (isAudioPlaying) {
      if (liveOutPeak > 0.0001) {
        const db = 20 * Math.log10(liveOutPeak);
        level = Math.min(1, Math.max(0, (db + 60) / 60));
        isHot = liveOutPeak > 1.0;
      }
    } else if (!workletNode && !isRackLocked()) {
      let energy = 0;
      for (const mod of MODULES) {
        if (!state[`${mod}_bypass`]) {
          energy += state[mod] * state[`${mod}_mix`];
        }
      }
      const baseLevel = Math.min(1, energy / 3.2 + (state.out_gain_db > 0 ? state.out_gain_db / 24 : 0));
      level = energy > 0.01 ? Math.min(1, Math.max(0.08, baseLevel)) : 0;
      isHot = state.out_gain_db > 4;
    }
    const levelStr = level.toFixed(3);
    if (lastMeterLevelStr !== levelStr) {
      meterEl.style.transform = `scaleX(${levelStr})`;
      lastMeterLevelStr = levelStr;
    }
    if (lastMeterHot !== isHot) {
      meterEl.classList.toggle("is-hot", isHot);
      lastMeterHot = isHot;
    }

    if (noiseDotEl) {
      const activeNoise = isAudioPlaying && !isRackLocked() && !state.noise_bypass
        ? Math.min(1, Math.max(0, liveNoiseActivity))
        : 0;
      const opStr = (0.15 + activeNoise * 0.85).toFixed(2);
      const tfStr = `scale(${(0.85 + activeNoise * 0.4).toFixed(2)})`;
      if (lastNoiseDotOpacity !== opStr) {
        noiseDotEl.style.opacity = opStr;
        lastNoiseDotOpacity = opStr;
      }
      if (lastNoiseDotTransform !== tfStr) {
        noiseDotEl.style.transform = tfStr;
        lastNoiseDotTransform = tfStr;
      }
    }
  }

  function tick(now) {
    rafId = null;
    if (!isRackVisible || document.hidden) return;
    const dt = lastTime ? Math.min(0.05, (now - lastTime) / 1000) : 1 / 60;
    lastTime = now;

    let stillAnimating = false;
    for (const param of Object.keys(knobTargets)) {
      const cur = knobDisplays[param];
      const tgt = knobTargets[param];
      let next = tgt;
      if (!reducedMotionQuery.matches) {
        next = stepSpring(cur, tgt, dt);
        if (Math.abs(next - tgt) > ANIM_EPSILON) {
          stillAnimating = true;
        }
      }
      knobDisplays[param] = next;
      if (next !== cur) {
        renderKnobVisual(param, next);
      }
    }

    let anyModuleActive = false;
    const rackLocked = isRackLocked();
    for (const mod of MODULES) {
      const val = knobDisplays[mod];
      const bypassed = rackLocked || Boolean(state[`${mod}_bypass`]);
      const tier = bypassed ? 0 : quantizeTier(val);
      if (tier > 0 && !reducedMotionQuery.matches) {
        anyModuleActive = true;
      }
    }

    const shouldThrottleCanvas = !stillAnimating && !isAudioPlaying && anyModuleActive;
    const shouldPaintCanvas = !shouldThrottleCanvas || (now - lastCanvasPaintTime >= IDLE_CANVAS_INTERVAL_MS);

    if (shouldPaintCanvas) {
      const phaseDt = shouldThrottleCanvas ? Math.min(0.1, (now - (lastCanvasPaintTime || now)) / 1000) : dt;
      lastCanvasPaintTime = now;
      for (const mod of MODULES) {
        const val = knobDisplays[mod];
        const bypassed = rackLocked || Boolean(state[`${mod}_bypass`]);
        const tier = bypassed ? 0 : quantizeTier(val);
        if (tier > 0 && !reducedMotionQuery.matches) {
          const speedStep = Math.round(val * 50);
          const speed = 0.65 + (speedStep / 50) * 2.1;
          animPhases[mod] = (animPhases[mod] + phaseDt * speed) % (1000 * TAU);
        }
        const stage = stageCanvases.get(mod);
        if (stage) {
          paintModuleHalo(mod, val, animPhases[mod], stage);
        }
      }
    }

    updateMeter();

    if (stillAnimating || anyModuleActive || isAudioPlaying) {
      rafId = requestAnimationFrame(tick);
    }
  }

  function ensureLoop() {
    if (rafId === null && isRackVisible && !document.hidden) {
      lastTime = performance.now();
      lastCanvasPaintTime = 0;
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
      commitParamChange(`${mod}_mode`, val);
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

  document.querySelectorAll("[data-module-toggle]").forEach((btn) => {
    const mod = btn.dataset.moduleToggle;
    if (!mod) return;
    btn.addEventListener("click", () => {
      const nextBypass = !state[`${mod}_bypass`];
      commitParamChange(`${mod}_bypass`, nextBypass);
      syncModuleBypassUI();
      ensureLoop();
    });
  });

  // Accessible ? popovers with hover, focus, click, Escape, outside click, and viewport clamping
  const popoverWraps = [];
  function clampPopover(popover) {
    if (popover.hidden) return;
    const margin = 12;
    const vw = document.documentElement.clientWidth;
    const maxW = Math.max(120, vw - margin * 2);
    popover.style.maxWidth = `${maxW}px`;
    popover.style.marginLeft = "0px";
    popover.classList.remove("is-below");
    const rect = popover.getBoundingClientRect();
    if (rect.width === 0 && rect.height === 0) return;
    if (rect.top < margin) {
      popover.classList.add("is-below");
    }
    const minLeft = margin;
    const maxLeft = Math.max(margin, vw - margin - rect.width);
    const clampedLeft = Math.min(Math.max(rect.left, minLeft), maxLeft);
    let shift = clampedLeft - rect.left;
    if (shift < 0) {
      shift = Math.max(margin - rect.left, Math.floor(shift * 10) / 10);
    } else if (shift > 0) {
      shift = Math.min((vw - margin) - rect.right, Math.ceil(shift * 10) / 10);
    }
    popover.style.marginLeft = shift !== 0 ? `${shift}px` : "0px";
  }

  function clampOpenPopovers() {
    for (const entry of popoverWraps) {
      if (!entry.popover.hidden) {
        clampPopover(entry.popover);
      }
    }
  }

  function closeAllPopovers(exceptWrap) {
    for (const entry of popoverWraps) {
      if (entry.wrap !== exceptWrap) {
        entry.pinned = false;
        entry.hovered = false;
        entry.focused = false;
        entry.popover.hidden = true;
        entry.btn.setAttribute("aria-expanded", "false");
      }
    }
  }

  document.querySelectorAll(".info-wrap").forEach((wrap) => {
    const btn = wrap.querySelector(".info-btn");
    const popover = wrap.querySelector(".info-popover");
    if (!btn || !popover) return;
    const entry = { wrap, btn, popover, pinned: false, hovered: false, focused: false };
    popoverWraps.push(entry);

    const sync = () => {
      const open = entry.pinned || entry.hovered || entry.focused;
      popover.hidden = !open;
      btn.setAttribute("aria-expanded", open ? "true" : "false");
      if (open) {
        clampPopover(popover);
      }
    };

    wrap.addEventListener("mouseenter", () => {
      entry.hovered = true;
      sync();
    });
    wrap.addEventListener("mouseleave", () => {
      entry.hovered = false;
      sync();
    });
    wrap.addEventListener("focusin", () => {
      entry.focused = true;
      sync();
    });
    wrap.addEventListener("focusout", (e) => {
      if (!wrap.contains(e.relatedTarget)) {
        entry.focused = false;
        sync();
      }
    });
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const willPin = !entry.pinned;
      closeAllPopovers(willPin ? wrap : null);
      entry.pinned = willPin;
      if (!willPin) {
        entry.hovered = false;
        entry.focused = false;
      }
      sync();
    });

    if (!popover.hidden) {
      clampPopover(popover);
    }
  });

  window.addEventListener("resize", clampOpenPopovers);
  window.addEventListener("scroll", clampOpenPopovers, { passive: true });
  if (document.fonts && document.fonts.ready) {
    document.fonts.ready.then(clampOpenPopovers);
  }

  const INFO_PROXIMITY_PX = 90;
  let proximityRafId = null;
  let lastMouseX = -9999;
  let lastMouseY = -9999;

  function updateInfoProximity() {
    proximityRafId = null;
    if (!hoverFineQuery.matches || reducedMotionQuery.matches) return;
    const radiusSq = INFO_PROXIMITY_PX * INFO_PROXIMITY_PX;
    for (const entry of popoverWraps) {
      const rect = entry.btn.getBoundingClientRect();
      if (rect.width === 0 && rect.height === 0) {
        entry.btn.classList.remove("is-nearby");
        continue;
      }
      const dx = Math.max(rect.left - lastMouseX, 0, lastMouseX - rect.right);
      const dy = Math.max(rect.top - lastMouseY, 0, lastMouseY - rect.bottom);
      entry.btn.classList.toggle("is-nearby", dx * dx + dy * dy <= radiusSq);
    }
  }

  document.addEventListener("mousemove", (e) => {
    if (!hoverFineQuery.matches || reducedMotionQuery.matches) return;
    lastMouseX = e.clientX;
    lastMouseY = e.clientY;
    if (proximityRafId === null) {
      proximityRafId = requestAnimationFrame(updateInfoProximity);
    }
  }, { passive: true });

  document.addEventListener("mouseleave", () => {
    for (const entry of popoverWraps) {
      entry.btn.classList.remove("is-nearby");
    }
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

  const downloadCombos = Array.from(document.querySelectorAll("[data-download-combo]")).map((root) => ({
    root,
    mainLink: root.querySelector("[data-download-main]"),
    osSpan: root.querySelector("[data-download-os]"),
    extSpan: root.querySelector("[data-download-ext]"),
    toggleBtn: root.querySelector(".download-combo-toggle"),
    menu: root.querySelector(".download-combo-menu"),
    items: Array.from(root.querySelectorAll(".download-combo-item")),
    closeTimer: null,
    hoverCloseTimer: null
  }));

  function detectDefaultAssetKey() {
    const plat = (navigator.userAgentData?.platform || navigator.platform || navigator.userAgent || "").toLowerCase();
    if (plat.includes("mac")) return "mac-pkg";
    if (plat.includes("linux") || plat.includes("x11")) return "linux-tar";
    return "win-exe";
  }

  function setDownloadComboOpen(combo, open) {
    if (!combo.menu || !combo.toggleBtn) return;
    if (combo.closeTimer) {
      clearTimeout(combo.closeTimer);
      combo.closeTimer = null;
    }
    if (combo.hoverCloseTimer) {
      clearTimeout(combo.hoverCloseTimer);
      combo.hoverCloseTimer = null;
    }
    combo.toggleBtn.setAttribute("aria-expanded", open ? "true" : "false");
    if (open) {
      for (const other of downloadCombos) {
        if (other !== combo) setDownloadComboOpen(other, false);
      }
      combo.menu.hidden = false;
      if (reducedMotionQuery.matches) {
        combo.menu.classList.add("is-open");
      } else {
        requestAnimationFrame(() => combo.menu.classList.add("is-open"));
      }
    } else {
      combo.menu.classList.remove("is-open");
      if (reducedMotionQuery.matches) {
        combo.menu.hidden = true;
      } else {
        combo.closeTimer = setTimeout(() => {
          if (!combo.menu.classList.contains("is-open")) {
            combo.menu.hidden = true;
          }
          combo.closeTimer = null;
        }, 220);
      }
    }
  }

  function closeAllDownloadCombos() {
    for (const combo of downloadCombos) {
      if (combo.menu && !combo.menu.hidden) {
        setDownloadComboOpen(combo, false);
      }
    }
  }

  function syncDownloadCombos(assetKey) {
    for (const combo of downloadCombos) {
      const targetItem = combo.items.find((item) => item.dataset.asset === assetKey) || combo.items[0];
      if (!targetItem) continue;
      const osLabel = targetItem.dataset.osLabel || "Windows";
      const extLabel = targetItem.dataset.extLabel || ".exe";
      if (combo.mainLink) {
        combo.mainLink.href = targetItem.href;
        combo.mainLink.dataset.asset = targetItem.dataset.asset || assetKey;
      }
      if (combo.osSpan) {
        combo.osSpan.textContent = osLabel;
      }
      if (combo.extSpan) {
        const isHero = combo.root.dataset.downloadCombo === "hero";
        combo.extSpan.textContent = isHero ? `(${extLabel})` : `(${osLabel})`;
      }
    }
  }

  for (const combo of downloadCombos) {
    const scheduleClose = () => {
      if (!hoverFineQuery.matches) return;
      if (combo.hoverCloseTimer) {
        clearTimeout(combo.hoverCloseTimer);
      }
      combo.hoverCloseTimer = setTimeout(() => {
        setDownloadComboOpen(combo, false);
      }, 220);
    };
    const openOnHover = () => {
      if (!hoverFineQuery.matches) return;
      if (combo.hoverCloseTimer) {
        clearTimeout(combo.hoverCloseTimer);
        combo.hoverCloseTimer = null;
      }
      setDownloadComboOpen(combo, true);
    };

    combo.toggleBtn?.addEventListener("mouseenter", openOnHover);
    combo.toggleBtn?.addEventListener("mouseleave", scheduleClose);
    combo.menu?.addEventListener("mouseenter", openOnHover);
    combo.menu?.addEventListener("mouseleave", scheduleClose);

    combo.toggleBtn?.addEventListener("click", (e) => {
      e.stopPropagation();
      if (hoverFineQuery.matches) return;
      const willOpen = combo.menu ? combo.menu.hidden || !combo.menu.classList.contains("is-open") : false;
      setDownloadComboOpen(combo, willOpen);
      if (!willOpen) {
        combo.toggleBtn.blur();
      }
    });
    combo.toggleBtn?.addEventListener("keydown", (e) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        const willOpen = combo.menu ? combo.menu.hidden || !combo.menu.classList.contains("is-open") : false;
        setDownloadComboOpen(combo, willOpen);
      }
    });
    for (const item of combo.items) {
      item.addEventListener("click", () => {
        if (item.dataset.asset) {
          syncDownloadCombos(item.dataset.asset);
        }
        closeAllDownloadCombos();
      });
    }
  }

  syncDownloadCombos(detectDefaultAssetKey());

  document.addEventListener("click", (e) => {
    if (!presetMenuEl.hidden && !presetMenuEl.contains(e.target) && !presetDropdownBtn.contains(e.target)) {
      togglePresetMenu(false);
    }
    if (!e.target.closest(".info-wrap")) {
      closeAllPopovers(null);
    }
    if (!e.target.closest("[data-download-combo]")) {
      closeAllDownloadCombos();
    }
  });

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      if (!presetMenuEl.hidden) {
        togglePresetMenu(false);
        presetDropdownBtn.focus();
      }
      for (const combo of downloadCombos) {
        if (combo.menu && !combo.menu.hidden) {
          const wasInside = combo.root.contains(document.activeElement);
          setDownloadComboOpen(combo, false);
          if (wasInside) combo.toggleBtn?.focus();
        }
      }
      for (const entry of popoverWraps) {
        if (!entry.popover.hidden) {
          const wasInside = entry.wrap.contains(document.activeElement);
          entry.pinned = false;
          entry.hovered = false;
          entry.focused = false;
          entry.popover.hidden = true;
          entry.btn.setAttribute("aria-expanded", "false");
          if (wasInside) entry.btn.focus();
        }
      }
    }
  });

  function setDawStatus(text) {
    if (!dawStatusEl) return;
    dawStatusEl.textContent = text || "";
    dawStatusEl.hidden = !text;
  }

  function showDawError(text) {
    if (!dawErrorEl) return;
    if (text) {
      dawErrorEl.textContent = text;
      dawErrorEl.hidden = false;
    } else {
      dawErrorEl.textContent = "";
      dawErrorEl.hidden = true;
    }
  }

  function syncModeSwitchUI() {
    if (dawModePresetBtn) {
      dawModePresetBtn.setAttribute("aria-pressed", dawMode === "preset" ? "true" : "false");
    }
    if (dawModeCustomBtn) {
      dawModeCustomBtn.setAttribute("aria-pressed", dawMode === "custom" ? "true" : "false");
    }
  }

  function syncTransportUI() {
    if (dawPlayBtn) {
      dawPlayBtn.setAttribute("aria-pressed", isAudioPlaying ? "true" : "false");
      const playIcon = dawPlayBtn.querySelector(".icon-play");
      const pauseIcon = dawPlayBtn.querySelector(".icon-pause");
      if (playIcon) playIcon.toggleAttribute("hidden", isAudioPlaying);
      if (pauseIcon) pauseIcon.toggleAttribute("hidden", !isAudioPlaying);
    }
    if (dawPlayLabel) {
      dawPlayLabel.textContent = isAudioPlaying ? "Пауза" : "Слушать";
    }
    if (dawBypassBtn) {
      dawBypassBtn.setAttribute("aria-pressed", globalBypass ? "true" : "false");
    }
    syncTrackStatesUI();
    syncModeSwitchUI();
  }

  async function validateAudioFilePreDecode(file) {
    if (!file) throw new Error("Файл не выбран.");
    const dotIdx = file.name.lastIndexOf(".");
    const ext = dotIdx >= 0 ? file.name.slice(dotIdx + 1).toLowerCase() : "";
    if (ext !== "wav" && ext !== "mp3") {
      throw new Error("Поддерживаются только файлы .wav и .mp3.");
    }
    if (file.size <= 0 || file.size > MAX_AUDIO_FILE_BYTES) {
      throw new Error("Размер файла должен быть не больше 20 МБ.");
    }
    const headerBuf = await file.slice(0, 12).arrayBuffer();
    const b = new Uint8Array(headerBuf);
    if (b.length < 4) {
      throw new Error("Файл слишком короткий для распознавания формата.");
    }
    if (ext === "wav") {
      const isRiff = b[0] === 0x52 && b[1] === 0x49 && b[2] === 0x46 && b[3] === 0x46;
      const isWave = b.length >= 12 && b[8] === 0x57 && b[9] === 0x41 && b[10] === 0x56 && b[11] === 0x45;
      if (!isRiff || !isWave) {
        throw new Error("Некорректный заголовок WAV (ожидается RIFF/WAVE).");
      }
    } else {
      const isId3 = b[0] === 0x49 && b[1] === 0x44 && b[2] === 0x33;
      const isMpegSync = b[0] === 0xff && (b[1] & 0xe0) === 0xe0 && (b[1] & 0x18) !== 0x08 && (b[1] & 0x06) !== 0x00;
      if (!isId3 && !isMpegSync) {
        throw new Error("Некорректный заголовок MP3 (ожидается ID3 или MPEG sync).");
      }
    }
  }

  function validateDecodedAudio(decoded) {
    if (!decoded || decoded.numberOfChannels < 1) {
      throw new Error("Аудиофайл не содержит каналов.");
    }
    if (!Number.isFinite(decoded.duration) || decoded.duration <= 0 || decoded.duration > MAX_AUDIO_DURATION_SEC) {
      throw new Error("Длительность аудио должна быть от 0 до 120 секунд.");
    }
    if (decoded.sampleRate < MIN_SAMPLE_RATE || decoded.sampleRate > MAX_SAMPLE_RATE) {
      throw new Error("Частота дискретизации должна быть в пределах 44100-192000 Гц.");
    }
  }

  async function prepareStereoBuffers(decoded, targetSampleRate) {
    let sourceBuf = decoded;
    if (decoded.sampleRate !== targetSampleRate) {
      const targetLength = Math.max(1, Math.ceil(decoded.duration * targetSampleRate));
      const offline = new OfflineAudioContext(2, targetLength, targetSampleRate);
      const src = offline.createBufferSource();
      src.buffer = decoded;
      src.connect(offline.destination);
      src.start(0);
      sourceBuf = await offline.startRendering();
    }
    const left = new Float32Array(sourceBuf.getChannelData(0));
    const right = sourceBuf.numberOfChannels > 1
      ? new Float32Array(sourceBuf.getChannelData(1))
      : new Float32Array(left);
    return { left, right };
  }

  async function decodeAndPrepareArrayBuffer(ctx, arrayBuf) {
    let decoded;
    try {
      decoded = await ctx.decodeAudioData(arrayBuf);
    } catch {
      throw new Error("Не удалось декодировать аудиофайл.");
    }
    validateDecodedAudio(decoded);
    return prepareStereoBuffers(decoded, ctx.sampleRate);
  }

  function sendTrackBuffersToWorklet(trackIdx, left, right) {
    if (!workletNode) return;
    if (!left || !right) {
      workletNode.port.postMessage({ type: "load-track", track: trackIdx, left: null, right: null });
      return;
    }
    const copyL = left.slice();
    const copyR = right.slice();
    workletNode.port.postMessage(
      { type: "load-track", track: trackIdx, left: copyL, right: copyR },
      [copyL.buffer, copyR.buffer]
    );
  }

  function sendAllTrackStateToWorklet(trackIdx) {
    const track = tracks[trackIdx];
    if (!track || !workletNode) return;
    if (track.presetIdx >= 0) {
      workletNode.port.postMessage({
        type: "apply-preset",
        track: trackIdx,
        presetIndex: track.presetIdx
      });
    } else {
      for (const [key, val] of Object.entries(track.params)) {
        postWorkletParam(trackIdx, key, val);
      }
    }
    for (const mod of MODULES) {
      const bypassKey = `${mod}_bypass`;
      if (track.params[bypassKey]) {
        postWorkletParam(trackIdx, bypassKey, true);
      }
    }
    workletNode.port.postMessage({ type: "set-track-mute", track: trackIdx, muted: track.muted });
    workletNode.port.postMessage({ type: "set-track-solo", track: trackIdx, solo: track.solo });
  }

  function syncAllTracksToWorklet() {
    if (!workletNode) return;
    for (let i = 0; i < 4; i += 1) {
      const track = tracks[i];
      if (track) {
        if (track.audio) {
          sendTrackBuffersToWorklet(i, track.audio.left, track.audio.right);
          track.decoded = true;
        } else {
          sendTrackBuffersToWorklet(i, null, null);
          track.decoded = false;
        }
        sendAllTrackStateToWorklet(i);
      } else {
        sendTrackBuffersToWorklet(i, null, null);
        workletNode.port.postMessage({ type: "set-track-mute", track: i, muted: false });
        workletNode.port.postMessage({ type: "set-track-solo", track: i, solo: false });
      }
    }
    if (activeTrackIdx >= 0) {
      workletNode.port.postMessage({ type: "set-active-track", track: activeTrackIdx });
    }
  }

  async function loadDefaultTrackLoop(trackIdx, ctx) {
    const track = presetTracks[trackIdx];
    if (!track) return;
    if (track.audio) {
      if (!track.decoded && dawMode === "preset") {
        sendTrackBuffersToWorklet(trackIdx, track.audio.left, track.audio.right);
        track.decoded = true;
      }
      return;
    }
    let rawBuf = track.rawBuffer;
    if (!rawBuf) {
      const res = await fetch(track.file);
      if (!res.ok) {
        throw new Error(`Не удалось загрузить ${track.label}`);
      }
      rawBuf = await res.arrayBuffer();
      track.rawBuffer = rawBuf;
    }
    track.audio = await decodeAndPrepareArrayBuffer(ctx, rawBuf.slice(0));
    if (dawMode === "preset") {
      sendTrackBuffersToWorklet(trackIdx, track.audio.left, track.audio.right);
      track.decoded = true;
    }
  }

  function prefetchPresetAssets() {
    if (preloadPromise) return preloadPromise;
    preloadPromise = (async () => {
      const wasmPromise = fetch(WASM_URL)
        .then((res) => (res.ok ? res.arrayBuffer() : null))
        .then((buf) => {
          if (buf) preloadedWasmBytes = buf;
        })
        .catch(() => {});

      const loopPromises = presetTracks.map(async (track) => {
        if (track.rawBuffer || !track.file) return;
        try {
          const res = await fetch(track.file);
          if (!res.ok) return;
          const rawBuf = await res.arrayBuffer();
          track.rawBuffer = rawBuf;
          if (!track.audio && "OfflineAudioContext" in window) {
            const offline = new OfflineAudioContext(2, 1, 48000);
            const decoded = await offline.decodeAudioData(rawBuf.slice(0));
            validateDecodedAudio(decoded);
            track.offlineDecoded = decoded;
          }
        } catch {
          // Background prefetch errors are handled gracefully on playback if needed
        }
      });

      await Promise.all([wasmPromise, ...loopPromises]);
    })();
    return preloadPromise;
  }

  function setDawMode(mode) {
    dawMode = mode;
    tracks = mode === "custom" ? customTracks : presetTracks;
    const preferred = (activeTrackIdx >= 0 && activeTrackIdx < tracks.length && !tracks[activeTrackIdx].muted)
      ? activeTrackIdx
      : findNextAvailableTrack(-1);
    activeTrackIdx = preferred;
    syncModeSwitchUI();
    renderTrackCards();
    if (activeTrackIdx >= 0) {
      selectTrack(activeTrackIdx);
    } else {
      syncTrackStatesUI();
      updateMeter();
      ensureLoop();
    }
    if (workletNode) {
      syncAllTracksToWorklet();
      if (mode === "preset" && audioCtx) {
        Promise.all(presetTracks.map((_, idx) => loadDefaultTrackLoop(idx, audioCtx))).catch((err) => {
          showDawError(err instanceof Error ? err.message : String(err));
        });
      }
    }
  }

  async function handleAddCustomFile(file) {
    if (customTracks.length >= 4) return;
    showDawError("");
    try {
      await validateAudioFilePreDecode(file);
      const AudioCtx = window.AudioContext || window.webkitAudioContext;
      if (!AudioCtx) {
        throw new Error("Браузер не поддерживает Web Audio API.");
      }
      const ctx = audioCtx || new AudioCtx();
      if (!audioCtx) audioCtx = ctx;
      const buf = await file.arrayBuffer();
      const audioData = await decodeAndPrepareArrayBuffer(ctx, buf);
      const newTrack = {
        id: `custom-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        label: file.name,
        file: "",
        defaultPreset: "default (clean)",
        presetIdx: 0,
        params: createTrackParams(0),
        muted: false,
        solo: false,
        audio: audioData,
        decoded: false,
        cardEl: null,
        selectBtn: null,
        muteBtn: null,
        soloBtn: null
      };
      customTracks.push(newTrack);
      dawMode = "custom";
      tracks = customTracks;
      activeTrackIdx = customTracks.length - 1;
      syncModeSwitchUI();
      renderTrackCards();
      selectTrack(activeTrackIdx);
      if (workletNode) {
        syncAllTracksToWorklet();
      }
    } catch (err) {
      showDawError(err instanceof Error ? err.message : String(err));
    }
  }

  function removeCustomTrack(idx) {
    if (dawMode !== "custom" || idx < 0 || idx >= customTracks.length) return;
    showDawError("");
    customTracks.splice(idx, 1);
    if (customTracks.length === 0) {
      setDawMode("preset");
      return;
    }
    if (activeTrackIdx === idx) {
      activeTrackIdx = findNextAvailableTrack(idx - 1);
    } else if (activeTrackIdx > idx) {
      activeTrackIdx -= 1;
    }
    renderTrackCards();
    if (activeTrackIdx >= 0) {
      selectTrack(activeTrackIdx);
    } else {
      syncTrackStatesUI();
      updateMeter();
      ensureLoop();
    }
    if (workletNode) {
      syncAllTracksToWorklet();
    }
  }

  async function ensureAudioEngine() {
    if (workletNode && wasmReady) return true;
    if (engineInitPromise) return engineInitPromise;

    engineInitPromise = (async () => {
      const AudioCtx = window.AudioContext || window.webkitAudioContext;
      if (!AudioCtx || !("audioWorklet" in AudioCtx.prototype)) {
        throw new Error("AudioWorklet не поддерживается в этом браузере.");
      }

      if (!audioCtx) {
        audioCtx = new AudioCtx();
      }
      if (audioCtx.state === "suspended") {
        await audioCtx.resume();
      }

      if (preloadPromise) {
        await preloadPromise;
      }

      const [wasmBytes] = await Promise.all([
        preloadedWasmBytes
          ? Promise.resolve(preloadedWasmBytes.slice(0))
          : fetch(WASM_URL).then((res) => {
            if (!res.ok) {
              throw new Error("Не найден модуль summertime.wasm (соберите crate summertime-wasm).");
            }
            return res.arrayBuffer();
          }),
        audioCtx.audioWorklet.addModule(WORKLET_URL)
      ]);

      const node = new AudioWorkletNode(audioCtx, "summertime-worklet", {
        numberOfInputs: 0,
        numberOfOutputs: 1,
        outputChannelCount: [2]
      });
      node.connect(audioCtx.destination);
      workletNode = node;

      const readyPromise = new Promise((resolve, reject) => {
        node.port.onmessage = (event) => {
          const msg = event.data;
          if (!msg) return;
          if (msg.type === "wasm-ready") {
            wasmReady = true;
            resolve();
          } else if (msg.type === "wasm-error") {
            reject(new Error(msg.error || "Ошибка инициализации WASM"));
          } else if (msg.type === "telemetry") {
            liveOutPeak = msg.peak || 0;
            liveNoiseActivity = msg.noiseActivity || 0;
          }
        };
      });

      node.port.postMessage({ type: "init-wasm", wasmBytes }, [wasmBytes]);
      await readyPromise;

      node.port.postMessage({ type: "set-global-bypass", bypass: globalBypass });
      if (dawMode === "preset") {
        await Promise.all(presetTracks.map(async (track, idx) => {
          if (!track.audio && track.offlineDecoded) {
            track.audio = await prepareStereoBuffers(track.offlineDecoded, audioCtx.sampleRate);
            track.offlineDecoded = null;
          }
          return loadDefaultTrackLoop(idx, audioCtx);
        }));
      }
      syncAllTracksToWorklet();
      setDawStatus("");
      return true;
    })();

    try {
      return await engineInitPromise;
    } catch (err) {
      engineInitPromise = null;
      workletNode = null;
      wasmReady = false;
      throw err;
    }
  }

  function renderTrackCards() {
    if (!dawTracksEl) return;
    dawTracksEl.innerHTML = "";
    tracks.forEach((track, idx) => {
      const card = document.createElement("div");
      card.className = "track-card";
      if (idx === activeTrackIdx) card.classList.add("is-active");
      const canSelectCard = () => !track.muted && (!tracks.some((t) => t.solo) || track.solo);
      card.addEventListener("click", (e) => {
        if (e.target.closest(".track-btn, .track-remove, .track-select")) return;
        if (!canSelectCard()) return;
        selectTrack(idx);
      });

      const head = document.createElement("div");
      head.className = "track-card-head";

      const selectBtn = document.createElement("button");
      selectBtn.type = "button";
      selectBtn.className = "track-select";
      selectBtn.setAttribute("aria-pressed", idx === activeTrackIdx ? "true" : "false");

      const nameEl = document.createElement("span");
      nameEl.className = "track-name";
      nameEl.textContent = track.label;
      nameEl.title = track.label;
      selectBtn.appendChild(nameEl);
      selectBtn.addEventListener("click", () => {
        if (!canSelectCard()) return;
        selectTrack(idx);
      });
      head.appendChild(selectBtn);

      const dotEl = document.createElement("span");
      dotEl.className = "track-active-dot";
      dotEl.setAttribute("aria-hidden", "true");
      head.appendChild(dotEl);

      if (dawMode === "custom") {
        const removeBtn = document.createElement("button");
        removeBtn.type = "button";
        removeBtn.className = "track-remove";
        removeBtn.setAttribute("aria-label", `Удалить дорожку ${track.label}`);
        removeBtn.title = "Удалить дорожку";
        removeBtn.innerHTML = "<svg width=\"10\" height=\"10\" viewBox=\"0 0 10 10\" aria-hidden=\"true\"><path d=\"M2 2L8 8M8 2L2 8\" stroke=\"currentColor\" stroke-width=\"1.4\" stroke-linecap=\"round\"/></svg>";
        removeBtn.addEventListener("click", (e) => {
          e.stopPropagation();
          removeCustomTrack(idx);
        });
        head.appendChild(removeBtn);
      }

      const actions = document.createElement("div");
      actions.className = "track-actions";

      const muteBtn = document.createElement("button");
      muteBtn.type = "button";
      muteBtn.className = "track-btn track-mute";
      muteBtn.textContent = "M";
      muteBtn.setAttribute("aria-label", `Заглушить дорожку ${track.label}`);
      muteBtn.setAttribute("aria-pressed", track.muted ? "true" : "false");
      muteBtn.addEventListener("click", () => {
        if (tracks.some((t) => t.solo) && !track.solo) return;
        track.muted = !track.muted;
        if (track.muted && track.solo) {
          track.solo = false;
        }
        if (workletNode) {
          workletNode.port.postMessage({ type: "set-track-mute", track: idx, muted: track.muted });
          workletNode.port.postMessage({ type: "set-track-solo", track: idx, solo: track.solo });
        }
        if (track.muted && idx === activeTrackIdx) {
          const nextIdx = findNextAvailableTrack(idx);
          if (nextIdx >= 0) {
            selectTrack(nextIdx);
            return;
          }
          activeTrackIdx = -1;
        } else if (!track.muted && activeTrackIdx < 0) {
          selectTrack(idx);
          return;
        }
        syncTrackStatesUI();
        updateMeter();
        ensureLoop();
      });

      const soloBtn = document.createElement("button");
      soloBtn.type = "button";
      soloBtn.className = "track-btn track-solo";
      soloBtn.textContent = "S";
      soloBtn.setAttribute("aria-label", `Соло дорожки ${track.label}`);
      soloBtn.setAttribute("aria-pressed", track.solo ? "true" : "false");
      soloBtn.addEventListener("click", () => {
        const nextSolo = !track.solo;
        if (nextSolo) {
          track.muted = false;
        }
        tracks.forEach((t, otherIdx) => {
          t.solo = otherIdx === idx ? nextSolo : false;
          if (workletNode) {
            workletNode.port.postMessage({ type: "set-track-mute", track: otherIdx, muted: t.muted });
            workletNode.port.postMessage({ type: "set-track-solo", track: otherIdx, solo: t.solo });
          }
        });
        if (nextSolo && activeTrackIdx !== idx) {
          selectTrack(idx);
        } else {
          syncTrackStatesUI();
          updateMeter();
          ensureLoop();
        }
      });

      actions.appendChild(muteBtn);
      actions.appendChild(soloBtn);

      card.appendChild(head);
      card.appendChild(actions);
      dawTracksEl.appendChild(card);

      track.cardEl = card;
      track.selectBtn = selectBtn;
      track.muteBtn = muteBtn;
      track.soloBtn = soloBtn;
    });

    if (dawMode === "custom" && customTracks.length < 4) {
      const ghostBtn = document.createElement("button");
      ghostBtn.type = "button";
      ghostBtn.className = "track-card-ghost";
      ghostBtn.setAttribute("aria-label", "Добавить аудиодорожку");
      ghostBtn.title = "Добавить аудиофайл (.wav или .mp3)";
      ghostBtn.innerHTML = "<svg class=\"track-ghost-plus\" width=\"24\" height=\"24\" viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M12 5V19M5 12H19\" stroke=\"currentColor\" stroke-width=\"1.75\" stroke-linecap=\"round\"/></svg>";
      ghostBtn.addEventListener("click", () => {
        dawCustomFileInput?.click();
      });
      ghostBtn.addEventListener("dragenter", (e) => {
        e.preventDefault();
        ghostBtn.classList.add("is-dragover");
      });
      ghostBtn.addEventListener("dragover", (e) => {
        e.preventDefault();
        ghostBtn.classList.add("is-dragover");
      });
      ghostBtn.addEventListener("dragleave", (e) => {
        if (!ghostBtn.contains(e.relatedTarget)) {
          ghostBtn.classList.remove("is-dragover");
        }
      });
      ghostBtn.addEventListener("drop", (e) => {
        e.preventDefault();
        ghostBtn.classList.remove("is-dragover");
        const dropped = e.dataTransfer?.files?.[0];
        if (dropped) handleAddCustomFile(dropped);
      });
      dawTracksEl.appendChild(ghostBtn);
    }
    syncTrackStatesUI();
  }

  async function loadTracksManifest() {
    try {
      const res = await fetch(MANIFEST_URL);
      if (!res.ok) throw new Error("Не удалось загрузить manifest.json");
      const data = await res.json();
      if (!data || !Array.isArray(data.tracks) || data.tracks.length === 0) {
        throw new Error("Пустой manifest.json дорожек");
      }
      presetTracks = data.tracks.slice(0, 4).map((item) => {
        const presetIdx = PRESETS.findIndex((p) => p.name === item.defaultPreset);
        const safePresetIdx = presetIdx >= 0 ? presetIdx : 0;
        return {
          id: String(item.id || ""),
          label: String(item.label || item.id || "track"),
          file: String(item.file || ""),
          defaultPreset: String(item.defaultPreset || ""),
          presetIdx: safePresetIdx,
          params: createTrackParams(safePresetIdx),
          muted: false,
          solo: false,
          rawBuffer: null,
          offlineDecoded: null,
          audio: null,
          decoded: false,
          cardEl: null,
          selectBtn: null,
          muteBtn: null,
          soloBtn: null
        };
      });
      tracks = presetTracks;
      renderTrackCards();
      selectTrack(0);
      prefetchPresetAssets();
    } catch (err) {
      setDawStatus("Мини-DAW недоступен без HTTP-сервера");
      showDawError(err instanceof Error ? err.message : String(err));
    }
  }

  dawModePresetBtn?.addEventListener("click", () => {
    if (dawMode !== "preset") {
      setDawMode("preset");
    }
  });

  dawModeCustomBtn?.addEventListener("click", () => {
    if (dawMode === "custom") return;
    if (customTracks.length > 0) {
      setDawMode("custom");
    } else {
      dawCustomFileInput?.click();
    }
  });

  dawCustomFileInput?.addEventListener("change", () => {
    const chosen = dawCustomFileInput.files?.[0];
    dawCustomFileInput.value = "";
    if (chosen) {
      handleAddCustomFile(chosen);
    }
  });

  dawPlayBtn?.addEventListener("click", async () => {
    showDawError("");
    if (isAudioPlaying) {
      isAudioPlaying = false;
      liveOutPeak = 0;
      liveNoiseActivity = 0;
      if (workletNode) {
        workletNode.port.postMessage({ type: "set-playing", playing: false });
      }
      syncTransportUI();
      updateMeter();
      setDawStatus("");
      ensureLoop();
      return;
    }

    try {
      dawPlayBtn.disabled = true;
      await ensureAudioEngine();
      if (audioCtx && audioCtx.state === "suspended") {
        await audioCtx.resume();
      }
      isAudioPlaying = true;
      workletNode.port.postMessage({ type: "set-playing", playing: true });
      syncTransportUI();
      setDawStatus("");
      ensureLoop();
    } catch (err) {
      isAudioPlaying = false;
      syncTransportUI();
      const msg = err instanceof Error ? err.message : String(err);
      setDawStatus("Ошибка аудиодвижка");
      showDawError(msg);
    } finally {
      dawPlayBtn.disabled = false;
    }
  });

  dawBypassBtn?.addEventListener("click", () => {
    globalBypass = !globalBypass;
    if (workletNode) {
      workletNode.port.postMessage({ type: "set-global-bypass", bypass: globalBypass });
    }
    syncTransportUI();
    ensureLoop();
  });

  document.addEventListener("visibilitychange", () => {
    if (!document.hidden && isRackVisible) {
      ensureLoop();
    }
  });

  if ("IntersectionObserver" in window) {
    const io = new IntersectionObserver((entries) => {
      isRackVisible = entries[0]?.isIntersecting ?? true;
      if (isRackVisible) ensureLoop();
    }, { threshold: 0.05 });
    io.observe(rackEl);
  }

  const demoVideo = document.querySelector(".media-figure video");
  const syncDemoVideoMotion = () => {
    if (!demoVideo) return;
    if (reducedMotionQuery.matches) {
      demoVideo.pause();
    } else {
      demoVideo.muted = true;
      demoVideo.play().catch(() => {});
    }
  };

  reducedMotionQuery.addEventListener("change", () => {
    ensureLoop();
    syncDemoVideoMotion();
  });

  document.querySelectorAll(".cmd-copy-btn[data-copy]").forEach((btn) => {
    let resetTimer = null;
    const defaultLabel = btn.textContent || "Копировать";
    btn.addEventListener("click", async () => {
      const text = btn.dataset.copy || "";
      if (!text) return;
      let copied = false;
      if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
        try {
          await navigator.clipboard.writeText(text);
          copied = true;
        } catch {
          copied = false;
        }
      }
      if (!copied) {
        const tmp = document.createElement("textarea");
        tmp.value = text;
        tmp.setAttribute("readonly", "");
        tmp.style.position = "fixed";
        tmp.style.opacity = "0";
        document.body.appendChild(tmp);
        tmp.select();
        try {
          copied = document.execCommand("copy");
        } catch {
          copied = false;
        }
        document.body.removeChild(tmp);
      }
      if (!copied) return;
      if (resetTimer) {
        clearTimeout(resetTimer);
      }
      btn.classList.add("is-copied");
      btn.textContent = "Скопировано";
      resetTimer = setTimeout(() => {
        btn.classList.remove("is-copied");
        btn.textContent = defaultLabel;
        resetTimer = null;
      }, 1800);
    });
  });

  buildPresetMenu();
  syncModeButtons();
  syncModuleBypassUI();
  syncTransportUI();
  updatePresetUI();
  for (const param of Object.keys(knobDisplays)) {
    renderKnobVisual(param, knobDisplays[param]);
  }
  loadTracksManifest();
  syncDemoVideoMotion();
  ensureLoop();
})();

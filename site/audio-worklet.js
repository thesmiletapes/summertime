const NUM_TRACKS = 4;
const SCRATCH_FRAMES = 128;
const TELEMETRY_INTERVAL_BLOCKS = 16;

class SummertimeWorkletProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.wasm = null;
    this.wasmMemory = null;
    this.leftPtr = 0;
    this.rightPtr = 0;
    this.cachedBuffer = null;
    this.leftView = null;
    this.rightView = null;

    this.playing = false;
    this.globalBypass = false;
    this.activeTrack = 0;
    this.pendingParams = [];
    this.pendingPresets = [];

    this.tracks = new Array(NUM_TRACKS);
    for (let i = 0; i < NUM_TRACKS; i += 1) {
      this.tracks[i] = {
        left: null,
        right: null,
        length: 0,
        pos: 0,
        muted: false,
        solo: false
      };
    }

    this.mixL = new Float32Array(SCRATCH_FRAMES);
    this.mixR = new Float32Array(SCRATCH_FRAMES);
    this.blockCounter = 0;
    this.peakHold = 0;
    this.noiseHold = 0;

    this.port.onmessage = (event) => {
      this.handleMessage(event.data);
    };
  }

  handleMessage(msg) {
    if (!msg || typeof msg !== "object") return;

    switch (msg.type) {
      case "init-wasm":
        this.initWasm(msg.wasmBytes);
        break;
      case "load-track": {
        const idx = msg.track | 0;
        if (idx < 0 || idx >= NUM_TRACKS) return;
        const t = this.tracks[idx];
        t.left = msg.left instanceof Float32Array ? msg.left : null;
        t.right = msg.right instanceof Float32Array ? msg.right : null;
        t.length = t.left && t.right ? Math.min(t.left.length, t.right.length) : 0;
        t.pos = 0;
        if (this.wasm) {
          this.wasm.wasm_reset_track(idx);
        }
        break;
      }
      case "set-playing":
        this.playing = Boolean(msg.playing);
        if (msg.reset) {
          for (let i = 0; i < NUM_TRACKS; i += 1) {
            this.tracks[i].pos = 0;
            if (this.wasm) {
              this.wasm.wasm_reset_track(i);
            }
          }
        }
        break;
      case "set-param":
        if (this.wasm) {
          this.wasm.wasm_set_param(msg.track | 0, msg.id | 0, Number(msg.value));
        } else {
          this.pendingParams.push(msg);
        }
        break;
      case "apply-preset":
        if (this.wasm) {
          this.wasm.wasm_apply_preset(msg.track | 0, msg.presetIndex | 0);
        } else {
          this.pendingPresets.push(msg);
        }
        break;
      case "set-track-mute": {
        const idx = msg.track | 0;
        if (idx >= 0 && idx < NUM_TRACKS) {
          this.tracks[idx].muted = Boolean(msg.muted);
        }
        break;
      }
      case "set-track-solo": {
        const idx = msg.track | 0;
        if (idx >= 0 && idx < NUM_TRACKS) {
          this.tracks[idx].solo = Boolean(msg.solo);
        }
        break;
      }
      case "set-global-bypass":
        this.globalBypass = Boolean(msg.bypass);
        if (this.wasm) {
          const val = this.globalBypass ? 1 : 0;
          for (let i = 0; i < NUM_TRACKS; i += 1) {
            this.wasm.wasm_set_param(i, 25, val);
          }
        }
        break;
      case "set-active-track": {
        const idx = msg.track | 0;
        if (idx >= 0 && idx < NUM_TRACKS) {
          this.activeTrack = idx;
        }
        break;
      }
      default:
        break;
    }
  }

  async initWasm(wasmBytes) {
    try {
      const result = await WebAssembly.instantiate(wasmBytes, {});
      const exports = result.instance.exports;
      const ok = exports.wasm_init(sampleRate, SCRATCH_FRAMES);
      if (!ok) {
        this.port.postMessage({ type: "wasm-error", error: "wasm_init failed" });
        return;
      }

      this.wasm = exports;
      this.wasmMemory = exports.memory;
      this.leftPtr = exports.wasm_get_left_ptr();
      this.rightPtr = exports.wasm_get_right_ptr();
      this.syncMemoryViews();

      for (let i = 0; i < this.pendingPresets.length; i += 1) {
        const p = this.pendingPresets[i];
        exports.wasm_apply_preset(p.track | 0, p.presetIndex | 0);
      }
      this.pendingPresets.length = 0;

      for (let i = 0; i < this.pendingParams.length; i += 1) {
        const p = this.pendingParams[i];
        exports.wasm_set_param(p.track | 0, p.id | 0, Number(p.value));
      }
      this.pendingParams.length = 0;

      if (this.globalBypass) {
        for (let i = 0; i < NUM_TRACKS; i += 1) {
          exports.wasm_set_param(i, 25, 1);
        }
      }

      const latency = exports.wasm_get_latency_samples ? exports.wasm_get_latency_samples() : 0;
      this.port.postMessage({ type: "wasm-ready", latency });
    } catch (err) {
      this.port.postMessage({
        type: "wasm-error",
        error: err instanceof Error ? err.message : String(err)
      });
    }
  }

  syncMemoryViews() {
    if (!this.wasmMemory) return;
    if (this.cachedBuffer !== this.wasmMemory.buffer) {
      this.cachedBuffer = this.wasmMemory.buffer;
      this.leftView = new Float32Array(this.cachedBuffer, this.leftPtr, SCRATCH_FRAMES);
      this.rightView = new Float32Array(this.cachedBuffer, this.rightPtr, SCRATCH_FRAMES);
    }
  }

  process(_inputs, outputs) {
    const output = outputs[0];
    if (!output || output.length === 0) return true;

    const outL = output[0];
    const outR = output.length > 1 ? output[1] : null;
    const totalFrames = outL.length;

    if (!this.playing || !this.wasm) {
      outL.fill(0);
      if (outR) outR.fill(0);
      return true;
    }

    this.syncMemoryViews();

    let anySolo = false;
    for (let t = 0; t < NUM_TRACKS; t += 1) {
      if (this.tracks[t].solo) {
        anySolo = true;
        break;
      }
    }

    let offset = 0;
    while (offset < totalFrames) {
      const chunk = Math.min(SCRATCH_FRAMES, totalFrames - offset);
      this.mixL.fill(0, 0, chunk);
      this.mixR.fill(0, 0, chunk);

      for (let t = 0; t < NUM_TRACKS; t += 1) {
        const track = this.tracks[t];
        const len = track.length;
        if (len === 0 || !track.left || !track.right) continue;

        const audible = anySolo ? track.solo : !track.muted;
        let pos = track.pos;

        if (!audible) {
          track.pos = (pos + chunk) % len;
          continue;
        }

        const srcL = track.left;
        const srcR = track.right;
        const dstL = this.leftView;
        const dstR = this.rightView;

        for (let i = 0; i < chunk; i += 1) {
          dstL[i] = srcL[pos];
          dstR[i] = srcR[pos];
          pos += 1;
          if (pos >= len) pos = 0;
        }
        track.pos = pos;

        this.wasm.wasm_process_track(t, chunk);

        if (t === this.activeTrack) {
          const noiseAct = this.wasm.wasm_last_noise_activity();
          if (noiseAct > this.noiseHold) {
            this.noiseHold = noiseAct;
          }
        }

        for (let i = 0; i < chunk; i += 1) {
          this.mixL[i] += dstL[i];
          this.mixR[i] += dstR[i];
        }
      }

      for (let i = 0; i < chunk; i += 1) {
        const sL = this.mixL[i];
        const sR = this.mixR[i];
        outL[offset + i] = sL;
        if (outR) outR[offset + i] = sR;
        const absL = sL < 0 ? -sL : sL;
        const absR = sR < 0 ? -sR : sR;
        if (absL > this.peakHold) this.peakHold = absL;
        if (absR > this.peakHold) this.peakHold = absR;
      }

      offset += chunk;
    }

    this.blockCounter += 1;
    if (this.blockCounter >= TELEMETRY_INTERVAL_BLOCKS) {
      this.port.postMessage({
        type: "telemetry",
        peak: this.peakHold,
        noiseActivity: this.noiseHold
      });
      this.blockCounter = 0;
      this.peakHold = 0;
      this.noiseHold = 0;
    }

    return true;
  }
}

registerProcessor("summertime-worklet", SummertimeWorkletProcessor);

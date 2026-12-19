import type { BackgroundSound } from "./types";

type CueType = "start" | "complete" | "break_complete" | "presence" | "ending_soon";

class SessionAudioEngine {
  private ctx: AudioContext | null = null;
  private bgNode: AudioNode | null = null;
  private bgGain: GainNode | null = null;
  private tickingTimer: number | null = null;
  private activeSound: BackgroundSound = "none";
  private volume = 0.7;
  private previewing = false;

  setVolume(percent: number): void {
    const clamped = Math.max(0, Math.min(100, percent));
    this.volume = clamped / 100;
    if (this.bgGain) {
      const base = this.activeSound === "brown_noise" ? 0.22 : 0.13;
      this.bgGain.gain.value = base * this.volume;
    }
  }

  private ensureContext(): AudioContext | null {
    if (typeof window === "undefined") return null;
    const AudioCtx =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AudioCtx) return null;
    if (!this.ctx) {
      this.ctx = new AudioCtx();
    }
    if (this.ctx.state === "suspended") {
      void this.ctx.resume().catch(() => {});
    }
    return this.ctx;
  }

  playCue(cue: CueType, enabled: boolean): void {
    if (!enabled) return;
    const ctx = this.ensureContext();
    if (!ctx) return;

    const now = ctx.currentTime;
    const vol = this.volume;
    const playTone = (freq: number, start: number, duration: number, peak = 0.1) => {
      const effectivePeak = Math.max(0.0002, peak * vol);
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = "sine";
      osc.frequency.setValueAtTime(freq, start);
      gain.gain.setValueAtTime(0.0001, start);
      gain.gain.exponentialRampToValueAtTime(effectivePeak, start + 0.02);
      gain.gain.exponentialRampToValueAtTime(0.0001, start + duration);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(start);
      osc.stop(start + duration + 0.02);
    };

    if (cue === "start") {
      playTone(523.25, now, 0.22);
      playTone(659.25, now + 0.09, 0.28);
    } else if (cue === "complete") {
      playTone(587.33, now, 0.25);
      playTone(783.99, now + 0.12, 0.32);
      playTone(1046.5, now + 0.24, 0.45);
    } else if (cue === "break_complete") {
      playTone(659.25, now, 0.22);
      playTone(523.25, now + 0.14, 0.35);
    } else if (cue === "presence") {
      playTone(440, now, 0.18, 0.04);
    } else if (cue === "ending_soon") {
      playTone(698.46, now, 0.16, 0.05);
      playTone(698.46, now + 0.2, 0.16, 0.05);
    }
  }

  previewBackground(sound: BackgroundSound): void {
    this.stopBackground();
    if (sound === "none") return;
    this.previewing = true;
    this.startBackground(sound);
  }

  stopPreview(): void {
    if (!this.previewing) return;
    this.previewing = false;
    this.stopBackground();
  }

  setBackgroundSound(sound: BackgroundSound, active: boolean): void {
    if (sound === "none") {
      this.previewing = false;
      this.stopBackground();
      return;
    }
    const target: BackgroundSound = active ? sound : "none";
    if (this.previewing && !active) {
      return;
    }
    if (active) {
      this.previewing = false;
    }
    if (target === this.activeSound) return;
    this.stopBackground();
    if (target === "none") return;
    this.startBackground(target);
  }

  private startBackground(target: Exclude<BackgroundSound, "none">): void {
    this.activeSound = target;
    const ctx = this.ensureContext();
    if (!ctx) return;

    if (target === "ticking") {
      this.tickingTimer = window.setInterval(() => {
        const c = this.ensureContext();
        if (!c) return;
        const t = c.currentTime;
        const osc = c.createOscillator();
        const g = c.createGain();
        osc.type = "triangle";
        osc.frequency.setValueAtTime(900, t);
        g.gain.setValueAtTime(Math.max(0.0002, 0.045 * this.volume), t);
        g.gain.exponentialRampToValueAtTime(0.0001, t + 0.035);
        osc.connect(g);
        g.connect(c.destination);
        osc.start(t);
        osc.stop(t + 0.04);
      }, 1000);
      return;
    }

    const bufferSize = ctx.sampleRate * 2;
    const buffer = ctx.createBuffer(1, bufferSize, ctx.sampleRate);
    const data = buffer.getChannelData(0);
    let lastOut = 0;
    for (let i = 0; i < bufferSize; i++) {
      const white = Math.random() * 2 - 1;
      if (target === "brown_noise") {
        lastOut = (lastOut + 0.02 * white) / 1.02;
        data[i] = lastOut * 2.5;
      } else {
        data[i] = white * 0.25;
      }
    }

    const source = ctx.createBufferSource();
    source.buffer = buffer;
    source.loop = true;

    const filter = ctx.createBiquadFilter();
    filter.type = "lowpass";
    filter.frequency.value = target === "brown_noise" ? 360 : 1200;

    const gain = ctx.createGain();
    const baseGain = target === "brown_noise" ? 0.22 : 0.13;
    gain.gain.value = baseGain * this.volume;

    source.connect(filter);
    filter.connect(gain);
    gain.connect(ctx.destination);
    source.start();

    this.bgNode = source;
    this.bgGain = gain;
  }

  stopBackground(): void {
    if (this.tickingTimer !== null) {
      window.clearInterval(this.tickingTimer);
      this.tickingTimer = null;
    }
    if (this.bgNode && "stop" in this.bgNode) {
      try {
        (this.bgNode as AudioBufferSourceNode).stop();
      } catch {
        // Ignorar si ya estaba detenido
      }
    }
    this.bgNode?.disconnect();
    this.bgGain?.disconnect();
    this.bgNode = null;
    this.bgGain = null;
    this.activeSound = "none";
  }
}

export const sessionAudio = new SessionAudioEngine();

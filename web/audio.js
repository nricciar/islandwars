// Procedural Web Audio SFX Engine — zero external audio assets required

class SoundEngine {
  constructor() {
    this.ctx = null;
    this.muted = false;
    this.lastPlayed = new Map();
  }

  unlock() {
    if (!this.ctx) {
      const AudioCtx = window.AudioContext || window.webkitAudioContext;
      if (AudioCtx) {
        this.ctx = new AudioCtx();
      }
    }
    if (this.ctx && this.ctx.state === "suspended") {
      this.ctx.resume().catch(() => {});
    }
  }

  setMuted(m) {
    this.muted = !!m;
  }

  isMuted() {
    return this.muted;
  }

  canPlay(tag, minIntervalMs) {
    if (this.muted || !this.ctx || this.ctx.state !== "running") return false;
    const now = performance.now();
    const prev = this.lastPlayed.get(tag) || 0;
    if (now - prev < minIntervalMs) return false;
    this.lastPlayed.set(tag, now);
    return true;
  }

  playTone(type, fStart, fEnd, dur, vol = 0.12) {
    const t = this.ctx.currentTime;
    const osc = this.ctx.createOscillator();
    const gain = this.ctx.createGain();
    osc.type = type;
    osc.frequency.setValueAtTime(fStart, t);
    osc.frequency.exponentialRampToValueAtTime(Math.max(20, fEnd), t + dur);
    gain.gain.setValueAtTime(vol, t);
    gain.gain.exponentialRampToValueAtTime(0.001, t + dur);
    osc.connect(gain);
    gain.connect(this.ctx.destination);
    osc.start(t);
    osc.stop(t + dur);
  }

  playNoise(dur, filterFreq, vol = 0.12, filterType = "bandpass") {
    const t = this.ctx.currentTime;
    const bufferSize = Math.floor(this.ctx.sampleRate * dur);
    const buffer = this.ctx.createBuffer(1, bufferSize, this.ctx.sampleRate);
    const data = buffer.getChannelData(0);
    for (let i = 0; i < bufferSize; i++) {
      data[i] = Math.random() * 2 - 1;
    }
    const src = this.ctx.createBufferSource();
    src.buffer = buffer;

    const filter = this.ctx.createBiquadFilter();
    filter.type = filterType;
    filter.frequency.setValueAtTime(filterFreq, t);

    const gain = this.ctx.createGain();
    gain.gain.setValueAtTime(vol, t);
    gain.gain.exponentialRampToValueAtTime(0.001, t + dur);

    src.connect(filter);
    filter.connect(gain);
    gain.connect(this.ctx.destination);
    src.start(t);
    src.stop(t + dur);
  }

  chop() {
    if (!this.canPlay("chop", 120)) return;
    this.playTone("triangle", 150, 58, 0.09, 0.10);
    this.playNoise(0.05, 850, 0.05, "bandpass");
  }

  mine() {
    if (!this.canPlay("mine", 130)) return;
    this.playTone("sine", 1180, 920, 0.08, 0.07);
    this.playTone("triangle", 1680, 1400, 0.06, 0.05);
  }

  muzzle(weaponCode) {
    if (weaponCode <= 1) {
      if (!this.canPlay("bow", 110)) return;
      this.playTone("triangle", 260, 120, 0.11, 0.09);
    } else {
      if (!this.canPlay("gun", 75)) return;
      this.playNoise(0.09, 1400, 0.14, "highpass");
      this.playTone("sawtooth", 210, 48, 0.08, 0.11);
    }
  }

  explosion() {
    if (!this.canPlay("boom", 160)) return;
    this.playNoise(0.55, 280, 0.28, "lowpass");
    this.playTone("sine", 105, 24, 0.50, 0.28);
  }

  build() {
    if (!this.canPlay("build", 80)) return;
    this.playTone("square", 240, 140, 0.08, 0.08);
    this.playTone("triangle", 420, 320, 0.07, 0.08);
  }

  upgrade() {
    if (!this.canPlay("upgrade", 100)) return;
    const t = this.ctx.currentTime;
    [440, 587, 880].forEach((freq, idx) => {
      const osc = this.ctx.createOscillator();
      const gain = this.ctx.createGain();
      osc.type = "triangle";
      osc.frequency.setValueAtTime(freq, t + idx * 0.055);
      gain.gain.setValueAtTime(0.09, t + idx * 0.055);
      gain.gain.exponentialRampToValueAtTime(0.001, t + idx * 0.055 + 0.14);
      osc.connect(gain);
      gain.connect(this.ctx.destination);
      osc.start(t + idx * 0.055);
      osc.stop(t + idx * 0.055 + 0.14);
    });
  }

  pickup() {
    if (!this.canPlay("pickup", 100)) return;
    this.playTone("sine", 540, 820, 0.12, 0.09);
  }

  airdrop() {
    if (!this.canPlay("airdrop", 500)) return;
    const t = this.ctx.currentTime;
    [293.66, 440.0].forEach((f) => {
      const osc = this.ctx.createOscillator();
      const gain = this.ctx.createGain();
      osc.type = "sawtooth";
      osc.frequency.setValueAtTime(f, t);
      osc.frequency.linearRampToValueAtTime(f * 1.12, t + 0.5);
      osc.frequency.linearRampToValueAtTime(f * 0.96, t + 0.95);
      const lpf = this.ctx.createBiquadFilter();
      lpf.type = "lowpass";
      lpf.frequency.setValueAtTime(750, t);
      gain.gain.setValueAtTime(0.001, t);
      gain.gain.linearRampToValueAtTime(0.09, t + 0.15);
      gain.gain.exponentialRampToValueAtTime(0.001, t + 0.98);
      osc.connect(lpf);
      lpf.connect(gain);
      gain.connect(this.ctx.destination);
      osc.start(t);
      osc.stop(t + 1.0);
    });
  }

  click() {
    if (!this.canPlay("click", 45)) return;
    this.playTone("sine", 620, 480, 0.04, 0.05);
  }

  missile() {
    if (!this.canPlay("missile", 110)) return;
    this.playNoise(0.24, 1600, 0.14, "bandpass");
    this.playTone("sawtooth", 180, 520, 0.22, 0.09);
  }

  heliAlert() {
    if (!this.canPlay("heli", 800)) return;
    const t = this.ctx.currentTime;
    // Urgent 3-pulse klaxon + deep rotor chop
    for (let i = 0; i < 3; i++) {
      const osc = this.ctx.createOscillator();
      const gain = this.ctx.createGain();
      osc.type = "sawtooth";
      osc.frequency.setValueAtTime(520, t + i * 0.22);
      osc.frequency.linearRampToValueAtTime(340, t + i * 0.22 + 0.16);
      gain.gain.setValueAtTime(0.11, t + i * 0.22);
      gain.gain.exponentialRampToValueAtTime(0.001, t + i * 0.22 + 0.18);
      osc.connect(gain);
      gain.connect(this.ctx.destination);
      osc.start(t + i * 0.22);
      osc.stop(t + i * 0.22 + 0.19);
    }
  }

  perkUnlock() {
    if (!this.canPlay("perk", 400)) return;
    const t = this.ctx.currentTime;
    [523.25, 659.25, 783.99, 1046.5].forEach((freq, idx) => {
      const osc = this.ctx.createOscillator();
      const gain = this.ctx.createGain();
      osc.type = "triangle";
      osc.frequency.setValueAtTime(freq, t + idx * 0.075);
      gain.gain.setValueAtTime(0.11, t + idx * 0.075);
      gain.gain.exponentialRampToValueAtTime(0.001, t + idx * 0.075 + 0.25);
      osc.connect(gain);
      gain.connect(this.ctx.destination);
      osc.start(t + idx * 0.075);
      osc.stop(t + idx * 0.075 + 0.26);
    });
  }

  roadkill() {
    if (!this.canPlay("roadkill", 150)) return;
    this.playTone("sawtooth", 140, 50, 0.14, 0.16);
    this.playNoise(0.12, 600, 0.14, "lowpass");
  }
}

export const soundEngine = new SoundEngine();
window.IslandAudio = soundEngine;

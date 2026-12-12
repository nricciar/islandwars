// Procedural Web Audio SFX + Adaptive MIDI-Style Synth Soundtrack Engine
// Zero external audio assets required — dual-bus mixer with independent Music & SFX volumes.

const STORAGE_KEY = "islandwars_audio_v1";

function midiToFreq(midi) {
  return 440 * Math.pow(2, (midi - 69) / 12);
}

// 3 Full Multi-Track Procedural MIDI Compositions (16 steps = 1 bar, 4-bar chord progressions, 8-bar phrasing)
const TRACKS = [
  {
    name: "Rust Belt Groove",
    bpm: 104,
    swing: 0.08,
    rimSnare: false,
    // Dm9 -> G13 -> Bbmaj7 -> A7sus4
    chords: [
      [50, 53, 57, 60, 64],
      [43, 53, 57, 59, 64],
      [46, 53, 57, 62, 65],
      [45, 52, 57, 62, 64],
    ],
    // 16-step bass patterns per bar (MIDI note or 0 = rest)
    bass: [
      [38, 0, 38, 0, 0, 38, 41, 0, 43, 0, 41, 0, 38, 0, 36, 0],
      [43, 0, 43, 0, 0, 43, 45, 0, 47, 0, 45, 0, 43, 0, 41, 0],
      [46, 0, 46, 0, 0, 46, 45, 0, 43, 0, 41, 0, 46, 0, 45, 0],
      [45, 0, 45, 0, 0, 45, 43, 0, 45, 0, 48, 0, 45, 43, 40, 0],
    ],
    // Pluck arpeggio motifs per bar
    arp: [
      [62, 0, 65, 0, 69, 0, 65, 64, 62, 0, 60, 0, 62, 0, 0, 0],
      [64, 0, 67, 0, 71, 0, 69, 0, 67, 0, 64, 0, 62, 0, 0, 0],
      [65, 0, 69, 0, 74, 0, 72, 0, 69, 0, 65, 0, 62, 0, 0, 0],
      [64, 0, 69, 0, 73, 0, 71, 0, 69, 0, 64, 0, 61, 0, 0, 0],
    ],
    // Lead melody that enters on bars 4..7 for 8-bar song evolution
    lead: [
      [74, 0, 0, 72, 74, 0, 77, 0, 76, 0, 74, 0, 72, 0, 69, 0],
      [71, 0, 0, 69, 71, 0, 74, 0, 76, 0, 74, 0, 71, 0, 67, 0],
      [74, 0, 77, 0, 81, 0, 77, 0, 74, 0, 72, 0, 69, 0, 65, 0],
      [76, 0, 0, 74, 73, 0, 69, 0, 73, 0, 76, 0, 74, 0, 0, 0],
    ],
    kick:  [1, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 1, 0, 0, 0, 0],
    snare: [0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0],
    hat:   [1, 0, 1, 1, 1, 0, 1, 0, 1, 0, 1, 1, 1, 0, 2, 0],
  },
  {
    name: "Midnight Raid",
    bpm: 112,
    swing: 0.0,
    rimSnare: false,
    // Am9 -> Fmaj7 -> Dm9 -> E7b9
    chords: [
      [45, 52, 57, 60, 64],
      [41, 48, 53, 57, 64],
      [50, 53, 57, 60, 64],
      [40, 47, 52, 56, 62],
    ],
    // Driving 8th-note synthwave rolling bass
    bass: [
      [33, 33, 45, 33, 33, 33, 45, 33, 33, 33, 45, 33, 36, 33, 38, 33],
      [29, 29, 41, 29, 29, 29, 41, 29, 29, 29, 41, 29, 33, 29, 36, 29],
      [38, 38, 50, 38, 38, 38, 50, 38, 38, 38, 50, 38, 41, 38, 40, 38],
      [40, 40, 52, 40, 40, 40, 52, 40, 40, 40, 52, 40, 44, 40, 47, 40],
    ],
    arp: [
      [69, 72, 76, 72, 69, 72, 76, 79, 76, 72, 69, 72, 64, 69, 72, 69],
      [65, 69, 72, 69, 65, 69, 72, 76, 72, 69, 65, 69, 64, 65, 69, 65],
      [62, 65, 69, 65, 62, 65, 69, 72, 69, 65, 62, 65, 60, 62, 65, 62],
      [64, 68, 71, 68, 64, 68, 71, 74, 71, 68, 64, 68, 62, 64, 68, 71],
    ],
    lead: [
      [81, 0, 0, 79, 76, 0, 72, 0, 76, 0, 0, 0, 74, 0, 72, 0],
      [77, 0, 0, 76, 72, 0, 69, 0, 72, 0, 76, 0, 74, 0, 0, 0],
      [74, 0, 77, 0, 81, 0, 79, 0, 77, 0, 74, 0, 72, 0, 69, 0],
      [76, 0, 0, 74, 71, 0, 68, 0, 71, 0, 74, 0, 76, 0, 0, 0],
    ],
    kick:  [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0],
    snare: [0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 1],
    hat:   [1, 1, 2, 1, 1, 1, 2, 1, 1, 1, 2, 1, 1, 1, 2, 1],
  },
  {
    name: "Island Drift",
    bpm: 94,
    swing: 0.12,
    rimSnare: true,
    // Em9 -> Cmaj7 -> Gmaj7 -> D6
    chords: [
      [40, 47, 52, 55, 62],
      [48, 52, 55, 59, 64],
      [43, 50, 55, 59, 66],
      [50, 54, 57, 59, 64],
    ],
    bass: [
      [40, 0, 0, 40, 0, 0, 43, 0, 45, 0, 0, 43, 0, 0, 40, 0],
      [36, 0, 0, 36, 0, 0, 40, 0, 43, 0, 0, 40, 0, 0, 36, 0],
      [43, 0, 0, 43, 0, 0, 47, 0, 50, 0, 0, 47, 0, 0, 43, 0],
      [38, 0, 0, 38, 0, 0, 42, 0, 45, 0, 0, 42, 0, 40, 38, 0],
    ],
    arp: [
      [64, 0, 67, 0, 71, 0, 74, 0, 71, 0, 67, 0, 64, 0, 0, 0],
      [64, 0, 67, 0, 71, 0, 76, 0, 71, 0, 67, 0, 64, 0, 0, 0],
      [67, 0, 71, 0, 74, 0, 78, 0, 74, 0, 71, 0, 67, 0, 0, 0],
      [66, 0, 69, 0, 71, 0, 74, 0, 71, 0, 69, 0, 66, 0, 0, 0],
    ],
    lead: [
      [76, 0, 0, 74, 71, 0, 0, 0, 74, 0, 71, 0, 67, 0, 0, 0],
      [76, 0, 79, 0, 76, 0, 74, 0, 71, 0, 0, 0, 67, 0, 0, 0],
      [74, 0, 78, 0, 79, 0, 78, 0, 74, 0, 71, 0, 67, 0, 0, 0],
      [74, 0, 0, 71, 69, 0, 66, 0, 69, 0, 71, 0, 74, 0, 0, 0],
    ],
    kick:  [1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0],
    snare: [0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0],
    hat:   [1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 2, 0],
  },
];

class SoundEngine {
  constructor() {
    this.ctx = null;
    this.masterGain = null;
    this.sfxGain = null;
    this.musicGain = null;
    this.delaySend = null;
    this.noiseBuffer = null;

    this.muted = false;
    this.sfxVolume = 0.75;
    this.musicVolume = 0.50;
    this.lastPlayed = new Map();

    // Music sequencer state
    this.trackIndex = 0;
    this.isNight = false;
    this.isIntense = false;
    this.seqTimer = null;
    this.nextStepTime = 0;
    this.currentStep = 0;
    this.currentBar = 0;

    this.loadPrefs();
  }

  loadPrefs() {
    try {
      const raw = localStorage.getItem(STORAGE_KEY);
      if (!raw) return;
      const p = JSON.parse(raw);
      if (typeof p.sfxVolume === "number") this.sfxVolume = Math.max(0, Math.min(1, p.sfxVolume));
      if (typeof p.musicVolume === "number") this.musicVolume = Math.max(0, Math.min(1, p.musicVolume));
      if (typeof p.muted === "boolean") this.muted = p.muted;
    } catch (_) {}
  }

  savePrefs() {
    try {
      localStorage.setItem(
        STORAGE_KEY,
        JSON.stringify({
          sfxVolume: this.sfxVolume,
          musicVolume: this.musicVolume,
          muted: this.muted,
        })
      );
    } catch (_) {}
  }

  unlock() {
    if (!this.ctx) {
      const AudioCtx = window.AudioContext || window.webkitAudioContext;
      if (!AudioCtx) return;
      this.ctx = new AudioCtx();

      // Master bus + gentle glue compressor so music + explosions never clip
      const comp = this.ctx.createDynamicsCompressor();
      comp.threshold.value = -14;
      comp.knee.value = 18;
      comp.ratio.value = 4;
      comp.attack.value = 0.004;
      comp.release.value = 0.16;
      comp.connect(this.ctx.destination);

      this.masterGain = this.ctx.createGain();
      this.masterGain.gain.value = this.muted ? 0 : 1;
      this.masterGain.connect(comp);

      this.sfxGain = this.ctx.createGain();
      this.sfxGain.gain.value = this.sfxVolume;
      this.sfxGain.connect(this.masterGain);

      this.musicGain = this.ctx.createGain();
      this.musicGain.gain.value = this.musicVolume * 0.65;
      this.musicGain.connect(this.masterGain);

      // Stereo Space-Echo delay bus for atmospheric synth depth
      this.delaySend = this.ctx.createGain();
      this.delaySend.gain.value = 0.34;
      const delayL = this.ctx.createDelay(1.0);
      const delayR = this.ctx.createDelay(1.0);
      delayL.delayTime.value = 0.28;
      delayR.delayTime.value = 0.42;
      const fbL = this.ctx.createGain();
      const fbR = this.ctx.createGain();
      fbL.gain.value = 0.34;
      fbR.gain.value = 0.30;
      const echoLpf = this.ctx.createBiquadFilter();
      echoLpf.type = "lowpass";
      echoLpf.frequency.value = 1900;

      this.delaySend.connect(delayL);
      this.delaySend.connect(delayR);
      delayL.connect(echoLpf);
      delayR.connect(echoLpf);
      echoLpf.connect(this.musicGain);
      delayL.connect(fbL);
      fbL.connect(delayR);
      delayR.connect(fbR);
      fbR.connect(delayL);

      // Reusable 1-second white noise buffer for drums & SFX
      const len = this.ctx.sampleRate;
      this.noiseBuffer = this.ctx.createBuffer(1, len, this.ctx.sampleRate);
      const ch = this.noiseBuffer.getChannelData(0);
      for (let i = 0; i < len; i++) {
        ch[i] = Math.random() * 2 - 1;
      }
    }

    if (this.ctx.state === "suspended") {
      this.ctx.resume().catch(() => {});
    }
    this.startMusicLoop();
  }

  syncGains() {
    if (!this.ctx || !this.masterGain) return;
    const t = this.ctx.currentTime;
    this.masterGain.gain.setTargetAtTime(this.muted ? 0 : 1, t, 0.02);
    this.sfxGain.gain.setTargetAtTime(this.sfxVolume, t, 0.02);
    this.musicGain.gain.setTargetAtTime(this.musicVolume * 0.65, t, 0.03);
  }

  setMuted(m) {
    this.muted = !!m;
    this.syncGains();
    this.savePrefs();
  }

  isMuted() {
    return this.muted;
  }

  setSfxVolume(v) {
    this.sfxVolume = Math.max(0, Math.min(1, Number(v) || 0));
    if (this.sfxVolume > 0 && this.muted) this.muted = false;
    this.syncGains();
    this.savePrefs();
  }

  setMusicVolume(v) {
    this.musicVolume = Math.max(0, Math.min(1, Number(v) || 0));
    if (this.musicVolume > 0 && this.muted) this.muted = false;
    this.unlock();
    this.syncGains();
    this.savePrefs();
  }

  getSfxVolume() {
    return this.sfxVolume;
  }

  getMusicVolume() {
    return this.musicVolume;
  }

  getTrackName() {
    return TRACKS[this.trackIndex % TRACKS.length].name;
  }

  nextTrack() {
    this.trackIndex = (this.trackIndex + 1) % TRACKS.length;
    this.currentStep = 0;
    this.currentBar = 0;
    this.unlock();
    return this.getTrackName();
  }

  setMood(isNight, isIntense) {
    this.isNight = !!isNight;
    this.isIntense = !!isIntense;
  }

  // ---- ADAPTIVE MIDI-STYLE SYNTH SOUNDTRACK SEQUENCER ----

  startMusicLoop() {
    if (this.seqTimer !== null || !this.ctx) return;
    this.nextStepTime = this.ctx.currentTime + 0.08;
    this.seqTimer = window.setInterval(() => this.scheduleMusicSteps(), 45);
  }

  scheduleMusicSteps() {
    if (!this.ctx || this.ctx.state !== "running") return;
    if (this.muted || this.musicVolume <= 0.005) {
      this.nextStepTime = this.ctx.currentTime + 0.08;
      return;
    }

    const lookAhead = 0.14;
    while (this.nextStepTime < this.ctx.currentTime + lookAhead) {
      const track = TRACKS[this.trackIndex % TRACKS.length];
      const bpm = track.bpm + (this.isIntense ? 6 : 0);
      const stepDur = 60 / bpm / 4; // 16th note
      const swingOff = this.currentStep % 2 === 1 ? stepDur * track.swing : 0;
      this.triggerStep(track, this.currentBar, this.currentStep, this.nextStepTime + swingOff, stepDur);

      this.nextStepTime += stepDur;
      this.currentStep++;
      if (this.currentStep >= 16) {
        this.currentStep = 0;
        this.currentBar++;
        // Auto-rotate to next track smoothly every 16 bars!
        if (this.currentBar >= 16) {
          this.currentBar = 0;
          this.trackIndex = (this.trackIndex + 1) % TRACKS.length;
        }
      }
    }
  }

  triggerStep(track, bar, step, t, stepDur) {
    const barIn4 = bar % 4;
    const phraseBar = bar % 8; // 0..3 = groove build, 4..7 = full lead & chorus

    // 1. Warm Analog Chord Pad on beat 1 of each bar
    if (step === 0) {
      const chord = track.chords[barIn4];
      this.synthPad(t, chord, stepDur * 15.6, this.isNight ? 0.085 : 0.072);
    }

    // 2. Drums (Kick, Snare/Rim, Hi-Hat)
    if (track.kick[step]) {
      this.synthKick(t, step === 0 ? 0.34 : 0.27);
    }
    if (track.snare[step]) {
      this.synthSnare(t, track.rimSnare, 0.17);
    }
    const hatCode = track.hat[step] || (this.isIntense && step % 2 === 1 ? 1 : 0);
    if (hatCode) {
      this.synthHat(t, hatCode === 2, hatCode === 2 ? 0.065 : 0.042);
    }

    // 3. Fat Detuned Moog Bassline
    const bNote = track.bass[barIn4][step];
    if (bNote > 0) {
      const cutoff = this.isIntense ? 950 : this.isNight ? 620 : 780;
      this.synthBass(t, bNote, stepDur * 1.45, 0.20, cutoff);
    }

    // 4. Stereo-Delayed Pluck Arp (enters from bar 1 onward, shimmers at Night)
    if (bar >= 1 || this.isNight) {
      const aNote = track.arp[barIn4][step];
      if (aNote > 0) {
        this.synthPluck(t, aNote, stepDur * 1.8, this.isNight ? 0.095 : 0.078);
      }
    }

    // 5. Soaring Synth Lead Motif on bars 4..7 (and during intense Patrol Heli / Climax!)
    if (phraseBar >= 4 || this.isIntense) {
      const lNote = track.lead[barIn4][step];
      if (lNote > 0) {
        this.synthLead(t, lNote, stepDur * 2.4, 0.085);
      }
    }
  }

  synthKick(t, vel) {
    const osc = this.ctx.createOscillator();
    const g = this.ctx.createGain();
    osc.type = "sine";
    osc.frequency.setValueAtTime(138, t);
    osc.frequency.exponentialRampToValueAtTime(42, t + 0.11);
    g.gain.setValueAtTime(vel, t);
    g.gain.exponentialRampToValueAtTime(0.001, t + 0.24);
    osc.connect(g);
    g.connect(this.musicGain);
    osc.start(t);
    osc.stop(t + 0.25);
  }

  synthSnare(t, rim, vel) {
    if (this.noiseBuffer) {
      const src = this.ctx.createBufferSource();
      src.buffer = this.noiseBuffer;
      const filt = this.ctx.createBiquadFilter();
      filt.type = rim ? "bandpass" : "highpass";
      filt.frequency.setValueAtTime(rim ? 1650 : 1200, t);
      const g = this.ctx.createGain();
      g.gain.setValueAtTime(vel * (rim ? 0.55 : 0.75), t);
      g.gain.exponentialRampToValueAtTime(0.001, t + (rim ? 0.07 : 0.15));
      src.connect(filt);
      filt.connect(g);
      g.connect(this.musicGain);
      src.start(t);
      src.stop(t + (rim ? 0.08 : 0.16));
    }
    const body = this.ctx.createOscillator();
    const bg = this.ctx.createGain();
    body.type = "triangle";
    body.frequency.setValueAtTime(rim ? 420 : 195, t);
    body.frequency.exponentialRampToValueAtTime(rim ? 260 : 92, t + 0.07);
    bg.gain.setValueAtTime(vel * 0.65, t);
    bg.gain.exponentialRampToValueAtTime(0.001, t + 0.09);
    body.connect(bg);
    bg.connect(this.musicGain);
    body.start(t);
    body.stop(t + 0.1);
  }

  synthHat(t, open, vel) {
    if (!this.noiseBuffer) return;
    const src = this.ctx.createBufferSource();
    src.buffer = this.noiseBuffer;
    const hp = this.ctx.createBiquadFilter();
    hp.type = "highpass";
    hp.frequency.setValueAtTime(7200, t);
    const g = this.ctx.createGain();
    const dur = open ? 0.14 : 0.045;
    g.gain.setValueAtTime(vel, t);
    g.gain.exponentialRampToValueAtTime(0.001, t + dur);
    src.connect(hp);
    hp.connect(g);
    g.connect(this.musicGain);
    src.start(t);
    src.stop(t + dur + 0.01);
  }

  synthBass(t, midi, dur, vel, cutoff) {
    const freq = midiToFreq(midi);
    const osc1 = this.ctx.createOscillator();
    const osc2 = this.ctx.createOscillator();
    osc1.type = "sawtooth";
    osc2.type = "triangle";
    osc1.frequency.setValueAtTime(freq, t);
    osc2.frequency.setValueAtTime(freq * 0.5, t); // sub-octave warmth

    const lpf = this.ctx.createBiquadFilter();
    lpf.type = "lowpass";
    lpf.Q.value = 3.2;
    lpf.frequency.setValueAtTime(cutoff * 1.9, t);
    lpf.frequency.exponentialRampToValueAtTime(Math.max(160, cutoff * 0.45), t + dur);

    const g = this.ctx.createGain();
    g.gain.setValueAtTime(0.001, t);
    g.gain.linearRampToValueAtTime(vel, t + 0.012);
    g.gain.exponentialRampToValueAtTime(0.001, t + dur);

    osc1.connect(lpf);
    osc2.connect(lpf);
    lpf.connect(g);
    g.connect(this.musicGain);
    osc1.start(t);
    osc2.start(t);
    osc1.stop(t + dur + 0.02);
    osc2.stop(t + dur + 0.02);
  }

  synthPad(t, midis, dur, vel) {
    const lpf = this.ctx.createBiquadFilter();
    lpf.type = "lowpass";
    lpf.frequency.setValueAtTime(this.isNight ? 780 : 1150, t);
    lpf.frequency.linearRampToValueAtTime(this.isNight ? 520 : 880, t + dur);

    const g = this.ctx.createGain();
    g.gain.setValueAtTime(0.001, t);
    g.gain.linearRampToValueAtTime(vel, t + 0.35);
    g.gain.setValueAtTime(vel * 0.85, t + Math.max(0.4, dur - 0.45));
    g.gain.exponentialRampToValueAtTime(0.001, t + dur);

    lpf.connect(g);
    g.connect(this.musicGain);

    for (const m of midis) {
      const f = midiToFreq(m);
      const osc = this.ctx.createOscillator();
      osc.type = "triangle";
      osc.frequency.setValueAtTime(f, t);
      osc.detune.setValueAtTime((m % 2 === 0 ? 5 : -5), t);
      osc.connect(lpf);
      osc.start(t);
      osc.stop(t + dur + 0.04);
    }
  }

  synthPluck(t, midi, dur, vel) {
    const freq = midiToFreq(midi);
    const osc = this.ctx.createOscillator();
    osc.type = "triangle";
    osc.frequency.setValueAtTime(freq, t);

    const filt = this.ctx.createBiquadFilter();
    filt.type = "lowpass";
    filt.frequency.setValueAtTime(3200, t);
    filt.frequency.exponentialRampToValueAtTime(620, t + dur);

    const g = this.ctx.createGain();
    g.gain.setValueAtTime(0.001, t);
    g.gain.linearRampToValueAtTime(vel, t + 0.008);
    g.gain.exponentialRampToValueAtTime(0.001, t + dur);

    osc.connect(filt);
    filt.connect(g);
    g.connect(this.musicGain);
    if (this.delaySend) g.connect(this.delaySend);
    osc.start(t);
    osc.stop(t + dur + 0.02);
  }

  synthLead(t, midi, dur, vel) {
    const freq = midiToFreq(midi);
    const osc1 = this.ctx.createOscillator();
    const osc2 = this.ctx.createOscillator();
    osc1.type = "sawtooth";
    osc2.type = "triangle";
    osc1.frequency.setValueAtTime(freq, t);
    osc2.frequency.setValueAtTime(freq, t);
    osc1.detune.setValueAtTime(6, t);
    osc2.detune.setValueAtTime(-6, t);

    const filt = this.ctx.createBiquadFilter();
    filt.type = "lowpass";
    filt.Q.value = 1.8;
    filt.frequency.setValueAtTime(2400, t);
    filt.frequency.exponentialRampToValueAtTime(950, t + dur);

    const g = this.ctx.createGain();
    g.gain.setValueAtTime(0.001, t);
    g.gain.linearRampToValueAtTime(vel, t + 0.02);
    g.gain.exponentialRampToValueAtTime(0.001, t + dur);

    osc1.connect(filt);
    osc2.connect(filt);
    filt.connect(g);
    g.connect(this.musicGain);
    if (this.delaySend) g.connect(this.delaySend);
    osc1.start(t);
    osc2.start(t);
    osc1.stop(t + dur + 0.03);
    osc2.stop(t + dur + 0.03);
  }

  // ---- PROCEDURAL SFX ENGINE (Routed through sfxGain) ----

  canPlay(tag, minIntervalMs) {
    if (this.muted || this.sfxVolume <= 0.005 || !this.ctx || this.ctx.state !== "running") {
      return false;
    }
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
    gain.connect(this.sfxGain);
    osc.start(t);
    osc.stop(t + dur);
  }

  playNoise(dur, filterFreq, vol = 0.12, filterType = "bandpass") {
    const t = this.ctx.currentTime;
    const src = this.ctx.createBufferSource();
    src.buffer = this.noiseBuffer;

    const filter = this.ctx.createBiquadFilter();
    filter.type = filterType;
    filter.frequency.setValueAtTime(filterFreq, t);

    const gain = this.ctx.createGain();
    gain.gain.setValueAtTime(vol, t);
    gain.gain.exponentialRampToValueAtTime(0.001, t + dur);

    src.connect(filter);
    filter.connect(gain);
    gain.connect(this.sfxGain);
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
      gain.connect(this.sfxGain);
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
      gain.connect(this.sfxGain);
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
    for (let i = 0; i < 3; i++) {
      const osc = this.ctx.createOscillator();
      const gain = this.ctx.createGain();
      osc.type = "sawtooth";
      osc.frequency.setValueAtTime(520, t + i * 0.22);
      osc.frequency.linearRampToValueAtTime(340, t + i * 0.22 + 0.16);
      gain.gain.setValueAtTime(0.11, t + i * 0.22);
      gain.gain.exponentialRampToValueAtTime(0.001, t + i * 0.22 + 0.18);
      osc.connect(gain);
      gain.connect(this.sfxGain);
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
      gain.connect(this.sfxGain);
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

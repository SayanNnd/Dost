// Plays blocks of PCM one after the other, and can stop at once.
export class Speaker {
  #ctx = null;
  #sources = new Set();
  #at = 0;
  #id = 0;
  #stopped = 0;
  #device = '';
  #meter = null;
  #loudness = null;
  #wave = new Float32Array(1024);

  /** False when this system can play only on its default device. */
  static get canRoute() {
    return 'setSinkId' in AudioContext.prototype;
  }

  /** Plays on this device from now on. '' is the default of the system. */
  async route(device) {
    if (!Speaker.canRoute || device === this.#device) return;
    this.#device = device;
    await this.#ctx?.setSinkId(device).catch(() => this.route(''));
  }

  /** For a block of sound: true when it plays, false when it is dropped. */
  play({ id, block, stop, soft }, rate = 24000) {
    if (stop) return this.stop();
    if (soft !== undefined) return this.#soften(soft);
    if (id <= this.#stopped) return false; // A late block of a sentence that was stopped.
    const ctx = (this.#ctx ??= new AudioContext({ sampleRate: rate, ...(this.#device && { sinkId: this.#device }) }));
    if (!this.#meter) {
      this.#meter = new AnalyserNode(ctx, { fftSize: 1024 });
      this.#loudness = new GainNode(ctx);
      this.#meter.connect(this.#loudness).connect(ctx.destination);
    }
    if (id > this.#id) {
      this.#id = id;
      this.#at = ctx.currentTime + 0.05;
    }
    const buffer = ctx.createBuffer(1, block.length, rate);
    const channel = buffer.getChannelData(0);
    for (let i = 0; i < block.length; i++) channel[i] = block[i] / 0x8000;
    const source = ctx.createBufferSource();
    source.buffer = buffer;
    source.connect(this.#meter);
    this.#at = Math.max(this.#at, ctx.currentTime + 0.02);
    source.start(this.#at);
    this.#at += buffer.duration;
    this.#sources.add(source);
    source.onended = () => this.#sources.delete(source);
    return true;
  }

  /** Somebody talks into the sentence: the voice becomes low, and later normal again. */
  #soften(on) {
    this.#loudness?.gain.setTargetAtTime(on ? 0.2 : 1, this.#ctx.currentTime, 0.03);
  }

  /** How loud the sound is at this moment: 0 is silence, and speech is about 0.1. */
  get level() {
    if (!this.#sources.size) return 0;
    this.#meter.getFloatTimeDomainData(this.#wave);
    return Math.sqrt(this.#wave.reduce((sum, v) => sum + v * v, 0) / this.#wave.length);
  }

  stop() {
    this.#stopped = this.#id;
    for (const source of this.#sources) source.stop();
    this.#sources.clear();
  }
}

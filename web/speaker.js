// Plays the sound that the emulator produces. Its clock and the sound card's
// differ slightly, so this keeps a little in hand and skips when it has too much.

const START = 0.06, MOST = 0.25;

registerProcessor('speaker', class extends AudioWorkletProcessor {
  constructor() {
    super();
    this.queue = [];
    this.held = 0; // frames in the queue
    this.at = 0; // position in its first part
    this.playing = false;
    this.waited = 0; // how long the first of the queue has been held back
    this.rate = sampleRate;
    this.port.onmessage = ({ data: { port } }) => {
      port.onmessage = ({ data: { rate, samples } }) => {
        if (rate !== this.rate) {
          this.queue = [];
          this.held = this.at = 0;
          this.rate = rate;
        }
        this.queue.push(samples);
        this.held += samples.length / 2;
        while (this.held > MOST * rate && this.queue.length > 1) {
          this.held -= this.queue.shift().length / 2;
          this.at = 0;
        }
      };
    };
  }

  process(_, [[left, right = left]]) {
    if (!this.playing) {
      this.waited = this.held ? this.waited + left.length : 0;
      // A short sound never fills the queue, so it has only to wait a little.
      if (this.held < START * this.rate && this.waited < START * sampleRate) return true;
    }
    this.playing = true;
    this.waited = 0;
    const step = this.rate / sampleRate;
    for (let i = 0; i < left.length; i++) {
      const part = this.queue[0];
      if (!part) {
        this.playing = false;
        break;
      }
      const n = Math.floor(this.at), mix = this.at - n, frames = part.length / 2;
      // The sample after the last one is the first of the next part.
      const after = n + 1 < frames ? part : this.queue[1] ?? part;
      const m = n + 1 < frames ? n + 1 : after === part ? n : 0;
      left[i] = (part[n * 2] * (1 - mix) + after[m * 2] * mix) / 32768;
      right[i] = (part[n * 2 + 1] * (1 - mix) + after[m * 2 + 1] * mix) / 32768;
      this.at += step;
      if (this.at >= frames) {
        this.at -= frames;
        this.held -= frames;
        this.queue.shift();
      }
    }
    return true;
  }
});

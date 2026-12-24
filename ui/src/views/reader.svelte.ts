/** Reads the manuscript aloud with a voice of the operating system. */

class Reader {
  available = 'speechSynthesis' in globalThis;
  on = $state(false);
  #marked: HTMLElement | null = null;
  #turn = 0;

  start(blocks: HTMLElement[], language: string): void {
    this.stop();
    this.on = true;
    void this.#read(blocks, language, ++this.#turn);
  }

  async #read(blocks: HTMLElement[], language: string, turn: number): Promise<void> {
    // Only voices on this device: others send the text to a company's server.
    const voices = speechSynthesis.getVoices().filter((v) => v.localService);
    const wanted = language.toLowerCase().split('-')[0]!;
    const voice = voices.find((v) => v.lang.toLowerCase().startsWith(wanted)) ?? voices[0];
    for (const block of blocks) {
      const text = block.textContent?.trim();
      if (!text || block.closest('li, figure')?.contains(block) === false) continue;
      if (turn !== this.#turn) return;
      this.#mark(block);
      await new Promise<void>((done) => {
        const speech = new SpeechSynthesisUtterance(text);
        speech.lang = voice?.lang ?? language;
        if (voice) speech.voice = voice;
        speech.onend = speech.onerror = () => done();
        speechSynthesis.speak(speech);
      });
    }
    if (turn === this.#turn) this.stop();
  }

  #mark(block: HTMLElement | null): void {
    this.#marked?.classList.remove('reading-aloud');
    this.#marked = block;
    block?.classList.add('reading-aloud');
    block?.scrollIntoView({ block: 'center', behavior: 'smooth' });
  }

  stop(): void {
    this.#turn++;
    this.on = false;
    this.#mark(null);
    if (this.available) speechSynthesis.cancel();
  }
}

export const reader = new Reader();

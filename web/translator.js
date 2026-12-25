// Loads the emulator, and gives it a way to compile the code it translates.

export async function load(source) {
  let emu;
  const host = {
    install(at, length, size) {
      try {
        const table = emu.__indirect_function_table;
        if (table.length < size) table.grow(Math.max(size - table.length, 1024));
        const module = new WebAssembly.Module(new Uint8Array(emu.memory.buffer, at, length));
        new WebAssembly.Instance(module, { e: emu });
        return 1;
      } catch (error) {
        console.warn('Translation failed:', error);
        return 0;
      }
    },
  };
  const { instance } = await WebAssembly.instantiate(source, { host });
  emu = instance.exports;
  return emu;
}

// A module with one function, which ends by calling itself.
const tailCalls = WebAssembly.validate(new Uint8Array(
  [0, 97, 115, 109, 1, 0, 0, 0, 1, 4, 1, 96, 0, 0, 3, 2, 1, 0, 10, 6, 1, 4, 0, 18, 0, 11]));

// Turns translation on. Call this once the machine exists.
export function translate(emu, threshold = 60000, tails = tailCalls) {
  emu.set_translation(threshold, emu.__indirect_function_table.length, tails);
}

// Lets go of functions whose code has changed. Call this between runs.
export function tidy(emu) {
  for (let f; (f = emu.dropped_function()) >= 0;) emu.__indirect_function_table.set(f, null);
}

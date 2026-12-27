// Real WebAssembly sandbox runtime for the `cook` programming language.
// Zero `eval`, zero `new Function`, zero JS regex transpiler.
// Loads the genuine Rust compiler, checker, formatter, disassembler, and stack VM (`cook.wasm`)
// executing inside WASM linear memory with a 10M-op step budget and no host JS/DOM access.
(function () {
  const encoder = new TextEncoder();
  const decoder = new TextDecoder("utf-8");

  let instancePromise = null;
  let wasmUrl = new URL("./assets/cook.wasm", document.currentScript?.src || location.href).href;

  function buildImports(getMemory) {
    return {
      env: {
        cook_host_now_ms() {
          return Date.now();
        },
        cook_host_random_bytes(ptr, len) {
          const mem = getMemory();
          if (!mem || len <= 0) return;
          const view = new Uint8Array(mem.buffer, ptr, len);
          if (globalThis.crypto && typeof globalThis.crypto.getRandomValues === "function") {
            // getRandomValues caps at 65536 bytes per call
            for (let offset = 0; offset < len; offset += 65536) {
              const chunk = view.subarray(offset, Math.min(offset + 65536, len));
              globalThis.crypto.getRandomValues(chunk);
            }
          } else {
            for (let i = 0; i < len; i++) {
              view[i] = Math.floor(Math.random() * 256);
            }
          }
        },
      },
    };
  }

  async function loadCookWasm() {
    if (!instancePromise) {
      instancePromise = (async () => {
        let instanceRef = null;
        const imports = buildImports(() => instanceRef?.exports?.memory);
        let result;
        const response = await fetch(wasmUrl);
        if (!response.ok) {
          throw new Error(`failed to fetch cook.wasm (HTTP ${response.status})`);
        }
        if (typeof WebAssembly.instantiateStreaming === "function") {
          try {
            result = await WebAssembly.instantiateStreaming(response.clone(), imports);
          } catch {
            // Fallback when server lacks `application/wasm` MIME type
            const bytes = await response.arrayBuffer();
            result = await WebAssembly.instantiate(bytes, imports);
          }
        } else {
          const bytes = await response.arrayBuffer();
          result = await WebAssembly.instantiate(bytes, imports);
        }
        instanceRef = result.instance;
        return instanceRef;
      })();
    }
    return instancePromise;
  }

  function callStringExport(instance, exportName, source) {
    const exports = instance.exports;
    const inputBytes = encoder.encode(source);
    const inPtr = inputBytes.length > 0 ? exports.cook_alloc(inputBytes.length) : 0;
    try {
      if (inputBytes.length > 0) {
        new Uint8Array(exports.memory.buffer, inPtr, inputBytes.length).set(inputBytes);
      }
      const packed = exports[exportName](inPtr, inputBytes.length);
      const outPtr = Number(packed >> 32n);
      const outLen = Number(packed & 0xffffffffn);
      const outBytes = new Uint8Array(exports.memory.buffer, outPtr, outLen);
      const text = decoder.decode(outBytes);
      return JSON.parse(text);
    } finally {
      if (inputBytes.length > 0 && inPtr) {
        exports.cook_dealloc(inPtr, inputBytes.length);
      }
    }
  }

  function readVersion(instance) {
    const packed = instance.exports.cook_version();
    const outPtr = Number(packed >> 32n);
    const outLen = Number(packed & 0xffffffffn);
    return decoder.decode(new Uint8Array(instance.exports.memory.buffer, outPtr, outLen));
  }

  window.cookWasmReady = loadCookWasm().then(inst => ({
    version: readVersion(inst),
    wasmUrl,
  }));

  window.setCookWasmUrl = function (url) {
    wasmUrl = url;
    instancePromise = null;
  };

  window.runCookWasm = async function (src, mode = "eval") {
    const exportMap = {
      eval: "cook_eval",
      dis: "cook_dis",
      fmt: "cook_fmt",
      check: "cook_check",
    };
    const fnName = exportMap[mode];
    if (!fnName) {
      return { ok: false, output: "", error: `unknown playground mode: ${mode}`, time_ms: 0, bytecode_bytes: 0 };
    }
    try {
      const instance = await loadCookWasm();
      return callStringExport(instance, fnName, src);
    } catch (err) {
      if (err instanceof WebAssembly.RuntimeError) {
        // A WASM trap poisons linear memory/stack state; force a fresh instance on next run.
        instancePromise = null;
      }
      return {
        ok: false,
        output: "",
        error: `cooked[WASM]: sandbox reset after trap (${err?.message || err})`,
        time_ms: 0,
        bytecode_bytes: 0,
      };
    }
  };
})();

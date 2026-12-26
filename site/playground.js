// Lightweight in-browser cook evaluator for the interactive playground.
// Masks string literals & comments first so keywords inside strings are never touched,
// handles balanced |> pipelines, clock pattern matching, blueprints, risk/flop/periodt,
// and produces roasted caret diagnostics with Levenshtein hints.
(function () {
  function levenshtein(a, b) {
    const dp = Array.from({ length: a.length + 1 }, (_, i) => [i]);
    for (let j = 1; j <= b.length; j++) dp[0][j] = j;
    for (let i = 1; i <= a.length; i++) {
      for (let j = 1; j <= b.length; j++) {
        const c = a[i - 1] === b[j - 1] ? 0 : 1;
        dp[i][j] = Math.min(dp[i - 1][j] + 1, dp[i][j - 1] + 1, dp[i - 1][j - 1] + c);
      }
    }
    return dp[a.length][b.length];
  }

  function formatDiag(code, msg, src, line, col, hint) {
    const lines = src.split("\n");
    const text = lines[line - 1] ?? "";
    const gutter = String(line).length;
    const caret = " ".repeat(Math.max(0, col - 1)) + "^";
    let out = `cooked[${code}]: ${msg}\n  --> playground.cook:${line}:${col}\n`;
    out += `  ${" ".repeat(gutter)} |\n  ${line} | ${text}\n  ${" ".repeat(gutter)} | ${caret}\n`;
    if (hint) out += `  try: ${hint}\n`;
    return out;
  }

  function isTruthy(v) {
    if (v === false || v === null || v === undefined || v === 0 || v === "") return false;
    if (Array.isArray(v) && v.length === 0) return false;
    if (typeof v === "object" && v !== null && !Array.isArray(v) && v.constructor === Object && Object.keys(v).length === 0) return false;
    return true;
  }

  function fmtVal(v) {
    if (v === null || v === undefined) return "ghost";
    if (v === true) return "nocap";
    if (v === false) return "cap";
    if (Array.isArray(v)) return "[" + v.map(x => typeof x === "string" ? JSON.stringify(x) : fmtVal(x)).join(", ") + "]";
    if (typeof v === "object") {
      return "{" + Object.entries(v).map(([k, val]) => `${k}: ${typeof val === "string" ? JSON.stringify(val) : fmtVal(val)}`).join(", ") + "}";
    }
    return String(v);
  }

  // Extract string literals & comments into placeholders so keyword rewrites NEVER touch them.
  function maskStringsAndComments(src) {
    const saved = [];
    let out = "";
    let i = 0;
    while (i < src.length) {
      if (src[i] === "/" && src[i + 1] === "/") {
        while (i < src.length && src[i] !== "\n") i++;
        continue;
      }
      if (src[i] === "/" && src[i + 1] === "*") {
        i += 2;
        while (i < src.length && !(src[i] === "*" && src[i + 1] === "/")) {
          if (src[i] === "\n") out += "\n";
          i++;
        }
        i += 2;
        continue;
      }
      if (src[i] === '"' || src[i] === "'") {
        const quote = src[i++];
        let inner = "";
        while (i < src.length && src[i] !== quote) {
          if (src[i] === "\\" && i + 1 < src.length) {
            inner += src[i] + src[i + 1];
            i += 2;
          } else {
            inner += src[i++];
          }
        }
        i++; // closing quote
        const token = `\x00STR${saved.length}\x00`;
        if (quote === '"' && inner.includes("${") && !inner.includes("\\${")) {
          // Recursively mask interpolation expressions lightly (supports ${expr})
          const jsTemplate = "`" + inner.replace(/\$\{([^}]+)\}/g, (_, e) => "${" + rewriteKeywordsOnly(e) + "}") + "`";
          saved.push(jsTemplate);
        } else {
          const decoded = inner
            .replace(/\\\$\{/g, "${")
            .replace(/\\n/g, "\n")
            .replace(/\\t/g, "\t")
            .replace(/\\r/g, "\r")
            .replace(/\\"/g, '"')
            .replace(/\\'/g, "'")
            .replace(/\\\\/g, "\\");
          saved.push(JSON.stringify(decoded));
        }
        out += token;
        continue;
      }
      out += src[i++];
    }
    return { masked: out, saved };
  }

  function restoreStrings(code, saved) {
    return code.replace(/\x00STR(\d+)\x00/g, (_, idx) => saved[Number(idx)]);
  }

  function rewriteKeywordsOnly(seg) {
    return seg
      .replace(/\bnocap\b/g, "true")
      .replace(/\bcap\b/g, "false")
      .replace(/\bghost\b/g, "null")
      .replace(/\bme\b/g, "this")
      .replace(/\baint\s+/g, "!")
      .replace(/\band\b/g, "&&")
      .replace(/\bor\b/g, "||")
      .replace(/\bisnt\b/g, "!==")
      .replace(/\bis\b/g, "===");
  }

  // Rewrite left-to-right `lhs |> fn(args)` or `lhs |> fn` with balanced paren scanning.
  function rewritePipes(code) {
    let idx = code.indexOf("|>");
    while (idx !== -1) {
      // Walk backward to find start of lhs expression (stops at `=`, `;`, `\n` unless continuing, `{`, `,`, `return`)
      let lhsEnd = idx;
      while (lhsEnd > 0 && /\s/.test(code[lhsEnd - 1])) lhsEnd--;
      let lhsStart = lhsEnd;
      let depth = 0;
      while (lhsStart > 0) {
        const ch = code[lhsStart - 1];
        if (ch === ")" || ch === "]") { depth++; lhsStart--; continue; }
        if (ch === "(" || ch === "[") {
          if (depth === 0) break;
          depth--; lhsStart--; continue;
        }
        if (depth === 0 && (ch === "=" || ch === ";" || ch === "{" || ch === "," || ch === "\n")) break;
        lhsStart--;
      }
      const lhs = code.slice(lhsStart, lhsEnd).trim();

      // Walk forward to read rhs callee and optional balanced (...)
      let rhsStart = idx + 2;
      while (rhsStart < code.length && /\s/.test(code[rhsStart])) rhsStart++;
      let rhsFnEnd = rhsStart;
      while (rhsFnEnd < code.length && /[a-zA-Z0-9_$.]/.test(code[rhsFnEnd])) rhsFnEnd++;
      const rhsFn = code.slice(rhsStart, rhsFnEnd);
      let after = rhsFnEnd;
      while (after < code.length && (code[after] === " " || code[after] === "\t")) after++;

      let replacement = "";
      let rhsEnd = rhsFnEnd;
      if (code[after] === "(") {
        let pDepth = 1;
        let cur = after + 1;
        while (cur < code.length && pDepth > 0) {
          if (code[cur] === "(") pDepth++;
          else if (code[cur] === ")") pDepth--;
          cur++;
        }
        rhsEnd = cur;
        const innerArgs = code.slice(after + 1, cur - 1).trim();
        replacement = innerArgs ? `${rhsFn}(${lhs}, ${innerArgs})` : `${rhsFn}(${lhs})`;
      } else {
        replacement = `${rhsFn}(${lhs})`;
      }

      code = code.slice(0, lhsStart) + replacement + code.slice(rhsEnd);
      idx = code.indexOf("|>");
    }
    return code;
  }

  // Rewrite `clock subj { era ... => ..., whatever => ... }` into a ternary chain.
  function rewriteClock(code) {
    let pos = code.search(/\bclock\b/);
    while (pos !== -1) {
      const braceOpen = code.indexOf("{", pos);
      if (braceOpen === -1) break;
      const subj = code.slice(pos + 5, braceOpen).trim();
      let depth = 1;
      let cur = braceOpen + 1;
      while (cur < code.length && depth > 0) {
        if (code[cur] === "{") depth++;
        else if (code[cur] === "}") depth--;
        cur++;
      }
      const body = code.slice(braceOpen + 1, cur - 1);
      const arms = [];
      let def = "null";
      const rawArms = body.split(/,\s*(?=(?:era|whatever)\b)|\n/);
      for (const raw of rawArms) {
        const line = raw.trim().replace(/,$/, "");
        if (!line) continue;
        const wm = line.match(/^whatever\s*=>\s*([\s\S]+)$/);
        if (wm) { def = wm[1].trim(); continue; }
        const em = line.match(/^era\s+(.+?)\s*=>\s*([\s\S]+)$/);
        if (em) {
          const pat = em[1].trim();
          const expr = em[2].trim();
          const rng = pat.match(/^(-?\d+)\.\.=(-?\d+)$/);
          if (rng) {
            arms.push(`(__s >= ${rng[1]} && __s <= ${rng[2]}) ? (${expr})`);
          } else if (pat.includes("|")) {
            const conds = pat.split("|").map(p => `__cook_eq(__s, ${p.trim()})`).join(" || ");
            arms.push(`(${conds}) ? (${expr})`);
          } else {
            arms.push(`__cook_eq(__s, ${pat}) ? (${expr})`);
          }
        }
      }
      const repl = `((__s) => (${arms.length ? arms.join(" : ") + " : " : ""}${def}))(${subj})`;
      code = code.slice(0, pos) + repl + code.slice(cur);
      pos = code.search(/\bclock\b/);
    }
    return code;
  }

  // Rewrite `blueprint Name(fields) { cook m() { ... } }` with balanced braces.
  function rewriteBlueprints(code) {
    let m;
    const re = /\bblueprint\s+([a-zA-Z_]\w*)\s*(?:\(([^)]*)\))?\s*\{/;
    while ((m = re.exec(code)) !== null) {
      const start = m.index;
      const name = m[1];
      const fields = (m[2] || "").split(",").map(s => s.trim()).filter(Boolean);
      const braceOpen = start + m[0].length - 1;
      let depth = 1;
      let cur = braceOpen + 1;
      while (cur < code.length && depth > 0) {
        if (code[cur] === "{") depth++;
        else if (code[cur] === "}") depth--;
        cur++;
      }
      const body = code.slice(braceOpen + 1, cur - 1);
      const assigns = fields.map(f => `this.${f} = ${f};`).join(" ");
      const methods = body.replace(/\bcook\s+([a-zA-Z_]\w*)\s*\(([^)]*)\)\s*\{/g, `${name}.prototype.$1 = function($2) {`);
      const repl = `function ${name}(${fields.join(", ")}) { if (!(this instanceof ${name})) return new ${name}(${fields.join(", ")}); ${assigns} }\n${methods}`;
      code = code.slice(0, start) + repl + code.slice(cur);
    }
    return code;
  }

  function preprocessCookToJS(src) {
    const { masked, saved } = maskStringsAndComments(src);
    let code = masked;

    // Loops
    code = code.replace(/\bspin\s+([a-zA-Z_]\w*)\s+in\s+([^\n{]+?)\.\.=([^\n{]+?)\s*\{/g, "for (let $1 of __cook_range($2, $3, true)) {");
    code = code.replace(/\bspin\s+([a-zA-Z_]\w*)\s+in\s+([^\n{]+?)\.\.([^\n{]+?)\s*\{/g, "for (let $1 of __cook_range($2, $3, false)) {");
    code = code.replace(/\bspin\s+([a-zA-Z_]\w*)\s+in\s+([^\n{]+?)\s*\{/g, "for (let $1 of $2) {");

    code = rewritePipes(code);
    code = rewriteClock(code);
    code = rewriteBlueprints(code);

    // Control flow & keywords (safe because strings/comments are masked!)
    code = code.replace(/\}\s*nah\s+fr\s+\(?([^\n{]+?)\)?\s*\{/g, "} else if ($1) {");
    code = code.replace(/\}\s*nah\s*\{/g, "} else {");
    code = code.replace(/\bfr\s+\(?([^\n{]+?)\)?\s*\{/g, "if ($1) {");
    code = code.replace(/\bgrind\s+\(?([^\n{]+?)\)?\s*\{/g, "while ($1) {");
    code = code.replace(/\blowkey\b/g, "let");
    code = code.replace(/\bdeadass\b/g, "const");
    code = code.replace(/\bcook\s*\(([^)]*)\)\s*=>/g, "($1) =>");
    code = code.replace(/\bcook\b/g, "function");
    code = code.replace(/\byeet\b/g, "return");
    code = code.replace(/\bdip\b/g, "break");
    code = code.replace(/\bskip\b/g, "continue");
    code = code.replace(/\brisk\b/g, "try");
    code = code.replace(/\bflop\s*\(([^)]*)\)/g, "catch ($1)");
    code = code.replace(/\bflop\b/g, "catch (_err)");
    code = code.replace(/\bperiodt\b/g, "finally");
    code = code.replace(/\bcrashout\b/g, "throw");
    code = rewriteKeywordsOnly(code);

    return restoreStrings(code, saved);
  }

  // Measure the header line offset added by `new Function(...)` for this JS engine (Chrome/V8 = 2, Firefox = 0/2, etc.).
  const FN_LINE_OFFSET = (() => {
    try {
      new Function("throw new Error('__probe__')")();
    } catch (e) {
      const m = String(e.stack || "").match(/(?:<anonymous>|Function):(\d+):(\d+)/);
      if (m) return Math.max(0, Number(m[1]) - 1);
    }
    return 2;
  })();

  function extractLineCol(err, src, msg) {
    const lines = src.split("\n");
    const stack = String(err && err.stack ? err.stack : "");
    // Prefer the innermost <anonymous> / Function frame matching our generated body
    const frameRe = /(?:<anonymous>|Function):(\d+):(\d+)/g;
    let m;
    while ((m = frameRe.exec(stack)) !== null) {
      const rawLine = Number(m[1]);
      const rawCol = Number(m[2]);
      const ln = rawLine - FN_LINE_OFFSET;
      if (ln >= 1 && ln <= lines.length) {
        return { line: ln, col: Math.max(1, rawCol) };
      }
    }
    // Fallback for assertion errors if engine hides stack lines
    if (err && err.isAssertion) {
      for (let i = 0; i < lines.length; i++) {
        if (/\b(?:bet|assert)\s*\(/.test(lines[i]) && (!msg || lines[i].includes(msg) || !msg.includes("assertion failed"))) {
          if (msg && lines[i].includes(msg)) {
            return { line: i + 1, col: Math.max(1, lines[i].indexOf("bet") + 1 || lines[i].indexOf("assert") + 1) };
          }
        }
      }
      for (let i = 0; i < lines.length; i++) {
        const b = lines[i].search(/\b(?:bet|assert)\s*\(/);
        if (b >= 0) return { line: i + 1, col: b + 1 };
      }
    }
    return { line: 1, col: 1 };
  }

  window.runCookPlayground = function (src) {
    const logs = [];
    const __cook_yap = (...args) => { logs.push(args.map(fmtVal).join(" ") + "\n"); };
    const __cook_spill = (...args) => { logs.push(args.map(fmtVal).join(" ")); };
    const __cook_bet = (cond, msg) => {
      if (!isTruthy(cond)) {
        const err = new Error(msg || "assertion failed — math ain't mathing");
        err.isAssertion = true;
        throw err;
      }
      return true;
    };
    const __cook_range = (a, b, inc) => {
      const out = [];
      const end = inc ? b : b - 1;
      for (let i = a; i <= end; i++) {
        if (out.length > 100000) throw new Error("range too huge");
        out.push(i);
      }
      return out;
    };
    const __cook_len = x => (typeof x === "string" || Array.isArray(x)) ? x.length : (x && typeof x === "object" ? Object.keys(x).length : 0);
    const __cook_str = x => fmtVal(x);
    const __cook_map = (arr, fn) => arr.map(fn);
    const __cook_filter = (arr, fn) => arr.filter(x => isTruthy(fn(x)));
    const __cook_reduce = (arr, fn, init) => init !== undefined ? arr.reduce(fn, init) : arr.reduce(fn);
    const __cook_eq = (a, b) => JSON.stringify(a) === JSON.stringify(b);

    try {
      if (/\byoink\b/.test(src)) {
        logs.push("// note: stdlib modules like http/fs/crypto run natively in the full Rust CLI binary.\n");
      }
      const code = preprocessCookToJS(src);
      const runner = new Function(
        "yap","spill","bet","assert","len","str","int","float","bool","range","map","filter","reduce","type_of","__cook_range","__cook_eq",
        code
      );
      runner(
        __cook_yap, __cook_spill, __cook_bet, __cook_bet, __cook_len, __cook_str,
        x => parseInt(x, 10), x => parseFloat(x), isTruthy,
        (a, b) => b === undefined ? __cook_range(0, a, false) : __cook_range(a, b, false),
        __cook_map, __cook_filter, __cook_reduce,
        x => x === null ? "ghost" : (Array.isArray(x) ? "list" : typeof x),
        __cook_range, __cook_eq
      );
      return { ok: true, output: logs.join("") || "(finished with no output — zero L's)" };
    } catch (err) {
      const priorOut = logs.length ? logs.join("") + (logs[logs.length - 1].endsWith("\n") ? "" : "\n") : "";
      const msg = String(err.message || err);
      const undefMatch = msg.match(/^(\w+) is not defined$/);
      if (undefMatch) {
        const bad = undefMatch[1];
        const lines = src.split("\n");
        let ln = 1, col = 1;
        for (let i = 0; i < lines.length; i++) {
          const idx = lines[i].indexOf(bad);
          if (idx >= 0) { ln = i + 1; col = idx + 1; break; }
        }
        const candidates = [];
        for (const l of lines) {
          for (const w of l.matchAll(/\b(?:lowkey|deadass|cook|blueprint)\s+([a-zA-Z_]\w*)/g)) {
            candidates.push(w[1]);
          }
        }
        candidates.push("yap","spill","bet","len","str","range","map","filter","reduce");
        let best = null, bestD = 3;
        for (const c of candidates) {
          if (c === bad) continue;
          const d = levenshtein(bad, c);
          if (d < bestD) { bestD = d; best = c; }
        }
        const hint = best
          ? `did you mean '${best}'? declare it with \`lowkey ${bad} = ...\``
          : `declare it first with \`lowkey ${bad} = ...\``;
        return { ok: false, output: priorOut + formatDiag("E201", `undefined variable '${bad}' — chat, we never met this guy`, src, ln, col, hint) };
      }
      const loc = extractLineCol(err, src, msg);
      const hint = err && err.isAssertion
        ? "check the condition passed to `bet(...)` — it evaluated to falsy"
        : /constant variable/i.test(msg)
          ? "declare it with `lowkey` instead of `deadass` if it needs to change"
          : "check your syntax or run in the native `cook` CLI for full bytecode trace";
      return { ok: false, output: priorOut + formatDiag("E300", msg, src, loc.line, loc.col, hint) };
    }
  };
})();

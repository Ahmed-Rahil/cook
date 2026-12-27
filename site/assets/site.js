/* cook multi-page docs runtime: theme, search <dialog>, drawer, TOC scrollspy, tabs, copy, highlighting */
(function () {
  const root = document.documentElement;
  const ROOT_PREFIX = root.dataset.root || "./";

  // 1. Theme toggle (localStorage + prefers-color-scheme)
  function applyTheme(theme) {
    root.dataset.theme = theme;
    try { localStorage.setItem("cook-theme", theme); } catch {}
    document.querySelectorAll("[data-theme-toggle]").forEach(btn => {
      const next = theme === "dark" ? "light" : "dark";
      btn.setAttribute("aria-label", `Switch to ${next} theme`);
      btn.innerHTML = theme === "dark"
        ? '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41"/></svg>'
        : '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"/></svg>';
    });
  }

  const initialTheme = (() => {
    try {
      const saved = localStorage.getItem("cook-theme");
      if (saved === "light" || saved === "dark") return saved;
    } catch {}
    return window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  })();
  applyTheme(initialTheme);

  document.addEventListener("DOMContentLoaded", () => {
    applyTheme(root.dataset.theme || initialTheme);

    document.querySelectorAll("[data-theme-toggle]").forEach(btn => {
      btn.addEventListener("click", () => {
        applyTheme(root.dataset.theme === "dark" ? "light" : "dark");
      });
    });

    // 2. Toast helper
    let toastEl = document.getElementById("toast");
    if (!toastEl) {
      toastEl = document.createElement("div");
      toastEl.id = "toast";
      toastEl.className = "toast";
      toastEl.setAttribute("role", "status");
      toastEl.setAttribute("aria-live", "polite");
      document.body.appendChild(toastEl);
    }
    let toastTimer;
    window.cookToast = function (msg) {
      toastEl.textContent = msg;
      toastEl.classList.add("show");
      clearTimeout(toastTimer);
      toastTimer = setTimeout(() => toastEl.classList.remove("show"), 1800);
    };

    // 3. Copy buttons (both inline [data-copy] and code-block copy buttons)
    function bindCopy(btn, getter) {
      btn.addEventListener("click", async () => {
        const text = getter();
        try {
          await navigator.clipboard.writeText(text);
          const prev = btn.textContent;
          btn.textContent = "Copied";
          btn.classList.add("copied");
          window.cookToast("Copied to clipboard");
          setTimeout(() => {
            btn.textContent = prev;
            btn.classList.remove("copied");
          }, 1400);
        } catch {
          window.cookToast("Copy failed — select manually");
        }
      });
    }

    document.querySelectorAll("[data-copy]").forEach(btn => {
      bindCopy(btn, () => btn.dataset.copy || "");
    });
    document.querySelectorAll(".code-block .copy-btn").forEach(btn => {
      bindCopy(btn, () => {
        const code = btn.closest(".code-block")?.querySelector("pre code");
        return code ? code.textContent : "";
      });
    });

    // 4. Mobile navigation drawer
    const menuBtn = document.querySelector("[data-menu-toggle]");
    const backdrop = document.querySelector(".sidebar-backdrop");
    function setDrawer(open) {
      document.body.classList.toggle("drawer-open", open);
      if (menuBtn) menuBtn.setAttribute("aria-expanded", String(open));
    }
    if (menuBtn) {
      menuBtn.addEventListener("click", () => setDrawer(!document.body.classList.contains("drawer-open")));
    }
    if (backdrop) {
      backdrop.addEventListener("click", () => setDrawer(false));
    }
    document.addEventListener("keydown", e => {
      if (e.key === "Escape" && document.body.classList.contains("drawer-open")) {
        setDrawer(false);
      }
    });

    // 5. Native <dialog> instant search (Cmd/Ctrl+K or /)
    const dialog = document.getElementById("search-dialog");
    const input = document.getElementById("search-input");
    const resultsEl = document.getElementById("search-results");
    const index = window.COOK_SEARCH_INDEX || [];
    let selectedIdx = 0;

    function openSearch() {
      if (!dialog) return;
      if (!dialog.open) dialog.showModal();
      input.value = "";
      renderResults("");
      input.focus();
    }

    function renderResults(query) {
      if (!resultsEl) return;
      const q = query.trim().toLowerCase();
      let matches;
      if (!q) {
        matches = index.slice(0, 8);
      } else {
        const terms = q.split(/\s+/);
        matches = index
          .map(item => {
            const hayTitle = item.title.toLowerCase();
            const haySection = (item.section || "").toLowerCase();
            const hayText = (item.text || "").toLowerCase();
            const hayTags = (item.tags || "").toLowerCase();
            let score = 0;
            for (const t of terms) {
              if (hayTitle.includes(t)) score += 10;
              else if (hayTags.includes(t)) score += 6;
              else if (haySection.includes(t)) score += 4;
              else if (hayText.includes(t)) score += 2;
              else return null;
            }
            return { item, score };
          })
          .filter(Boolean)
          .sort((a, b) => b.score - a.score)
          .slice(0, 14)
          .map(x => x.item);
      }

      selectedIdx = 0;
      resultsEl.textContent = "";
      if (!matches.length) {
        const li = document.createElement("li");
        li.className = "search-empty";
        li.append(`No results for "${q}" — try searching `);
        const suggestions = ["clock", "http", "E301", "blueprint"];
        suggestions.forEach((s, idx) => {
          const c = document.createElement("code");
          c.textContent = s;
          li.append(c);
          if (idx < suggestions.length - 2) li.append(", ");
          else if (idx === suggestions.length - 2) li.append(", or ");
        });
        li.append(".");
        resultsEl.append(li);
        return;
      }

      const frag = document.createDocumentFragment();
      matches.forEach((m, i) => {
        const li = document.createElement("li");
        const a = document.createElement("a");
        a.href = ROOT_PREFIX + m.url;
        if (i === 0) a.className = "selected";

        const titleEl = document.createElement("span");
        titleEl.className = "sr-title";
        titleEl.textContent = m.title;

        const metaEl = document.createElement("span");
        metaEl.className = "sr-meta";
        metaEl.textContent = m.section || "Docs";

        const snippetEl = document.createElement("span");
        snippetEl.className = "sr-snippet";
        snippetEl.textContent = m.text;

        a.append(titleEl, metaEl, snippetEl);
        li.append(a);
        frag.append(li);
      });
      resultsEl.append(frag);
    }

    document.querySelectorAll("[data-search-open]").forEach(btn => {
      btn.addEventListener("click", openSearch);
    });

    if (dialog && !("closedBy" in HTMLDialogElement.prototype)) {
      const outside = (e) => {
        const r = dialog.getBoundingClientRect();
        return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
      };
      let pressedOutside = false;
      dialog.addEventListener("pointerdown", e => { pressedOutside = outside(e); });
      dialog.addEventListener("pointerup", e => { if (pressedOutside && outside(e)) dialog.close(); });
    }

    if (input) {
      input.addEventListener("input", () => renderResults(input.value));
      input.addEventListener("keydown", e => {
        const links = Array.from(resultsEl.querySelectorAll("li a"));
        if (!links.length) return;
        if (e.key === "ArrowDown") {
          e.preventDefault();
          selectedIdx = (selectedIdx + 1) % links.length;
        } else if (e.key === "ArrowUp") {
          e.preventDefault();
          selectedIdx = (selectedIdx - 1 + links.length) % links.length;
        } else if (e.key === "Enter") {
          e.preventDefault();
          links[selectedIdx]?.click();
          return;
        } else {
          return;
        }
        links.forEach((l, i) => l.classList.toggle("selected", i === selectedIdx));
        links[selectedIdx].scrollIntoView({ block: "nearest" });
      });
    }

    document.addEventListener("keydown", e => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        openSearch();
      } else if (e.key === "/" && !/INPUT|TEXTAREA/.test(document.activeElement?.tagName || "") && !dialog?.open) {
        e.preventDefault();
        openSearch();
      }
    });

    // 6. Accessible Tabs (.tabs) with hidden="until-found" and beforematch
    document.querySelectorAll(".tabs").forEach(group => {
      const tabs = Array.from(group.querySelectorAll('[role="tab"]'));
      const panels = tabs.map(t => document.getElementById(t.dataset.panel || ""));
      function select(idx) {
        tabs.forEach((t, i) => {
          const active = i === idx;
          t.setAttribute("aria-selected", String(active));
          t.tabIndex = active ? 0 : -1;
          const p = panels[i];
          if (!p) return;
          if (active) {
            p.removeAttribute("hidden");
            p.setAttribute("tabindex", "0");
          } else {
            p.setAttribute("hidden", "until-found");
            p.removeAttribute("tabindex");
          }
        });
      }
      tabs.forEach((tab, i) => {
        tab.addEventListener("click", () => select(i));
        tab.addEventListener("keydown", e => {
          if (e.key === "ArrowRight") {
            e.preventDefault();
            const next = (i + 1) % tabs.length;
            select(next);
            tabs[next].focus();
          } else if (e.key === "ArrowLeft") {
            e.preventDefault();
            const prev = (i - 1 + tabs.length) % tabs.length;
            select(prev);
            tabs[prev].focus();
          }
        });
      });
      panels.forEach((p, i) => {
        if (p) p.addEventListener("beforematch", () => select(i));
      });
      // Optional OS auto-select
      if (group.dataset.osTabs === "true" && /Win/i.test(navigator.platform || navigator.userAgent)) {
        const winIdx = tabs.findIndex(t => /windows/i.test(t.textContent || ""));
        if (winIdx >= 0) select(winIdx);
      }
    });

    // 7. Auto right-hand "On this page" TOC + scrollspy
    const tocNav = document.getElementById("toc-nav");
    const article = document.querySelector(".doc-article");
    if (tocNav && article) {
      const headings = Array.from(article.querySelectorAll("h2[id], h3[id]"));
      if (headings.length === 0) {
        tocNav.closest(".toc")?.remove();
      } else {
        tocNav.innerHTML = headings.map(h => {
          const text = (h.firstChild?.textContent || h.textContent || "").replace(/#$/, "").trim();
          const cls = h.tagName === "H3" ? "level-3" : "";
          return `<a href="#${h.id}" class="${cls}">${text}</a>`;
        }).join("");

        const tocLinks = Array.from(tocNav.querySelectorAll("a"));
        if (CSS.supports && CSS.supports("scroll-target-group: auto")) {
          const syncAria = () => {
            const cur = tocNav.querySelector("a:target-current");
            tocLinks.forEach(a => a.setAttribute("aria-current", a === cur ? "true" : "false"));
          };
          syncAria();
          document.addEventListener("scrollend", syncAria);
        } else {
          const obs = new IntersectionObserver(entries => {
            for (const entry of entries) {
              if (entry.isIntersecting) {
                const id = entry.target.id;
                tocLinks.forEach(a => {
                  const active = a.getAttribute("href") === `#${id}`;
                  a.classList.toggle("target-current", active);
                  a.setAttribute("aria-current", active ? "true" : "false");
                });
              }
            }
          }, { rootMargin: "-15% 0px -70% 0px", threshold: 0 });
          headings.forEach(h => obs.observe(h));
        }
      }
    }

    // 8. Lightweight syntax highlighter for code blocks (safe single-pass tokenizer)
    function esc(s) {
      return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
    }
    const COOK_KW = new Set([
      "lowkey","deadass","nocap","cap","ghost","cook","yeet","fr","nah",
      "clock","era","whatever","spin","in","grind","dip","skip","risk",
      "flop","periodt","crashout","blueprint","me","yoink","from","as",
      "drop","chill","holup","aint","and","or","is","isnt","static"
    ]);
    const COOK_BI = new Set([
      "yap","spill","listen","bet","assert","type_of","len","str","int","float","bool",
      "range","keys","values","entries","push","pop","shift","slice","join","split",
      "sort","reverse","map","filter","reduce","each","find","some","every","contains",
      "clone","exit","spawn","sleep","channel","panic","Error","repr","format"
    ]);
    const COOK_TY = new Set(["int","float","str","bool","list","map","ghost","fn","any","num"]);
    const JS_KW = new Set(["let","const","var","function","return","if","else","switch","case","default","for","of","while","break","continue","try","catch","finally","throw","class","this","import","export","from","async","await","true","false","null","new"]);
    const PY_KW = new Set(["def","return","if","elif","else","match","case","for","in","while","break","continue","try","except","finally","raise","class","self","import","from","async","await","True","False","None","and","or","not","assert"]);

    function highlightCookLike(src, lang) {
      const kwSet = lang === "js" ? JS_KW : lang === "py" ? PY_KW : COOK_KW;
      const re = /(\/\/[^\n]*|\/\*[\s\S]*?\*\/|#[^\n]*|"""[\s\S]*?"""|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|\b0[xX][0-9a-fA-F_]+\b|\b0[bB][01_]+\b|\b\d[\d_]*(?:\.\d[\d_]*)?\b|\b[A-Za-z_]\w*\b)/g;
      let out = "";
      let last = 0;
      let m;
      while ((m = re.exec(src)) !== null) {
        out += esc(src.slice(last, m.index));
        const tok = m[0];
        if (tok.startsWith("//") || tok.startsWith("/*") || (lang === "py" && tok.startsWith("#"))) {
          out += `<span class="tok-cm">${esc(tok)}</span>`;
        } else if (tok.startsWith('"') || tok.startsWith("'")) {
          out += `<span class="tok-st">${esc(tok)}</span>`;
        } else if (/^\d/.test(tok)) {
          out += `<span class="tok-nu">${esc(tok)}</span>`;
        } else if (kwSet.has(tok)) {
          out += `<span class="tok-kw">${esc(tok)}</span>`;
        } else if (lang === "cook" && COOK_BI.has(tok)) {
          out += `<span class="tok-bi">${esc(tok)}</span>`;
        } else if (lang === "cook" && COOK_TY.has(tok)) {
          out += `<span class="tok-ty">${esc(tok)}</span>`;
        } else if (src[m.index + tok.length] === "(") {
          out += `<span class="tok-fn">${esc(tok)}</span>`;
        } else {
          out += esc(tok);
        }
        last = m.index + tok.length;
      }
      out += esc(src.slice(last));
      return out;
    }

    function highlightShell(src) {
      return src.split("\n").map(line => {
        if (/^\s*#/.test(line)) return `<span class="tok-cm">${esc(line)}</span>`;
        return esc(line).replace(/^(\$\s+)/, '<span class="prompt-sigil">$1</span>');
      }).join("\n");
    }

    document.querySelectorAll("pre code[data-lang]").forEach(el => {
      const lang = el.dataset.lang;
      const raw = el.textContent || "";
      if (lang === "cook" || lang === "js" || lang === "py") {
        el.innerHTML = highlightCookLike(raw, lang);
      } else if (lang === "sh" || lang === "bash" || lang === "powershell") {
        el.innerHTML = highlightShell(raw);
      }
    });
  });
})();

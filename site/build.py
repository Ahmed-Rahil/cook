#!/usr/bin/env python3
"""Static multi-page documentation site generator for cook v1.0.0.
Outputs 17 dedicated HTML pages, search-index.js, and verifies every internal link.
"""
import html
import json
import os
import re
from pathlib import Path
from pages_content import PAGES, SIDEBAR, code, callout

SITE_DIR = Path(__file__).resolve().parent
# TODO_RELEASE: bump RELEASE_TAG once the new GitHub release tag is published.
RELEASE_TAG = "v1.0.0"

FLAT_NAV = [
    (path, label)
    for _group, items in SIDEBAR
    for path, label in items
]

def rel_prefix(page_path: str) -> str:
    depth = page_path.count("/")
    return "../" * depth if depth > 0 else "./"

def render_head(title: str, desc: str, root: str) -> str:
    return f'''<!DOCTYPE html>
<html lang="en" data-root="{root}">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>{html.escape(title)} — cook</title>
  <meta name="description" content="{html.escape(desc)}">
  <link rel="icon" type="image/svg+xml" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'%3E%3Crect width='32' height='32' rx='6' fill='%23d94e1f'/%3E%3Ctext x='16' y='21' font-family='monospace' font-size='14' font-weight='700' text-anchor='middle' fill='%23fff'%3E%26gt;_%3C/text%3E%3C/svg%3E">
  <link rel="preconnect" href="https://fonts.googleapis.com">
  <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
  <link href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600;700&family=JetBrains+Mono:wght@400;500;600;700&family=Space+Grotesk:wght@600;700&display=swap" rel="stylesheet">
  <script>
    try {{
      var t = localStorage.getItem("cook-theme");
      if (t !== "light" && t !== "dark") {{
        t = window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
      }}
      document.documentElement.dataset.theme = t;
    }} catch (e) {{}}
  </script>
  <link rel="stylesheet" href="{root}assets/site.css">
</head>'''

def render_navbar(root: str, active: str, show_menu: bool = False) -> str:
    def nav_attr(key, extra_cls=""):
        classes = []
        if extra_cls:
            classes.append(extra_cls)
        aria = ""
        if active == key:
            classes.append("active")
            aria = ' aria-current="page"'
        cls_attr = f' class="{" ".join(classes)}"' if classes else ""
        return f"{cls_attr}{aria}"
    menu_btn = (
        '<button type="button" class="menu-btn" data-menu-toggle aria-label="Toggle documentation menu" aria-expanded="false">'
        '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M4 6h16M4 12h16M4 18h16"/></svg>'
        '</button>'
        if show_menu else ""
    )
    return f'''  <a href="#main-content" class="skip-link">Skip to content</a>
  <header class="navbar">
    <div class="navbar-inner">
      {menu_btn}
      <a href="{root}index.html" class="brand">
        <span class="brand-mark">&gt;_</span>
        <span>cook</span>
        <span class="brand-ver">{RELEASE_TAG}</span>
      </a>
      <button type="button" class="search-trigger" data-search-open aria-label="Search documentation">
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>
        <span class="search-label">Search docs...</span>
        <kbd>Ctrl K</kbd>
      </button>
      <div class="nav-spacer"></div>
      <nav class="nav-links" aria-label="Primary navigation">
        <a href="{root}docs/index.html"{nav_attr("docs", "hide-xs")}>Docs</a>
        <a href="{root}docs/stdlib.html"{nav_attr("stdlib", "hide-sm")}>Stdlib</a>
        <a href="{root}playground/index.html"{nav_attr("playground")}>Playground</a>
        <a href="{root}download/index.html"{nav_attr("download")}>Download</a>
      </nav>
      <div class="nav-actions">
        <a href="https://github.com/Ahmed-Rahil/cook" class="icon-btn" aria-label="View cook on GitHub" target="_blank" rel="noopener noreferrer">
          <svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M12 .5C5.65.5.5 5.65.5 12c0 5.08 3.29 9.39 7.86 10.91.58.1.79-.25.79-.56v-2c-3.2.7-3.87-1.36-3.87-1.36-.52-1.33-1.28-1.68-1.28-1.68-1.05-.72.08-.7.08-.7 1.16.08 1.77 1.19 1.77 1.19 1.03 1.77 2.7 1.26 3.36.96.1-.75.4-1.26.73-1.55-2.55-.29-5.24-1.28-5.24-5.68 0-1.26.45-2.28 1.19-3.09-.12-.29-.52-1.46.11-3.05 0 0 .97-.31 3.18 1.18a11 11 0 0 1 5.8 0c2.2-1.49 3.17-1.18 3.17-1.18.63 1.59.23 2.76.11 3.05.74.81 1.19 1.83 1.19 3.09 0 4.41-2.69 5.39-5.25 5.67.41.35.78 1.05.78 2.12v3.14c0 .31.21.67.8.56A11.5 11.5 0 0 0 23.5 12C23.5 5.65 18.35.5 12 .5Z"/></svg>
        </a>
        <button type="button" class="icon-btn" data-theme-toggle aria-label="Switch theme"></button>
      </div>
    </div>
  </header>'''

def render_search_dialog() -> str:
    return '''  <dialog id="search-dialog" class="search-dialog" closedby="any" aria-label="Search cook documentation">
    <div class="search-input-row">
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>
      <input id="search-input" type="text" inputmode="search" enterkeyhint="search" placeholder="Search guides, keywords, stdlib, error codes..." autocomplete="off" autofocus>
      <form method="dialog" style="margin:0;"><button type="submit" class="btn btn-secondary btn-sm">Esc</button></form>
    </div>
    <ul id="search-results" class="search-results" aria-live="polite"></ul>
  </dialog>'''

def render_footer(root: str) -> str:
    return f'''  <footer class="site-footer">
    <div class="footer-inner">
      <div><strong>cook {RELEASE_TAG}</strong> — MIT License. Standalone pure-Rust bytecode VM, zero external crates.</div>
      <div class="footer-links">
        <a href="{root}docs/index.html">Docs</a>
        <a href="{root}docs/stdlib.html">Stdlib</a>
        <a href="{root}docs/cli.html">CLI</a>
        <a href="{root}playground/index.html">Playground</a>
        <a href="{root}download/index.html">Download</a>
      </div>
    </div>
  </footer>
{render_search_dialog()}
  <script src="{root}assets/search-index.js"></script>
  <script src="{root}assets/site.js"></script>'''

def render_sidebar(current_path: str, root: str) -> str:
    parts = ['<div class="sidebar-backdrop"></div>', '<aside class="sidebar" aria-label="Documentation sidebar">']
    for group_name, items in SIDEBAR:
        parts.append(f'<div class="sidebar-group"><p class="sidebar-group-title">{html.escape(group_name)}</p><ul class="sidebar-list">')
        for item_path, label in items:
            cur = ' aria-current="page"' if item_path == current_path else ""
            parts.append(f'<li><a href="{root}{item_path}"{cur}>{html.escape(label)}</a></li>')
        parts.append('</ul></div>')
    parts.append('</aside>')
    return "\n".join(parts)

def render_pager(idx: int, root: str) -> str:
    links = []
    if idx > 0:
        pp, pl = FLAT_NAV[idx - 1]
        links.append(f'<a href="{root}{pp}" class="pager-link prev"><span class="pager-label">&larr; Previous</span><span class="pager-title">{html.escape(pl)}</span></a>')
    if idx + 1 < len(FLAT_NAV):
        np, nl = FLAT_NAV[idx + 1]
        links.append(f'<a href="{root}{np}" class="pager-link next"><span class="pager-label">Next &rarr;</span><span class="pager-title">{html.escape(nl)}</span></a>')
    return '<nav class="doc-pager" aria-label="Page pagination">' + "".join(links) + '</nav>'

def build_docs_pages():
    nav_index = {path: i for i, (path, _) in enumerate(FLAT_NAV)}
    search_items = []
    for page in PAGES:
        path = page["path"]
        root = rel_prefix(path)
        active = "stdlib" if path == "docs/stdlib.html" else "docs"
        idx = nav_index[path]

        out_html = f'''{render_head(page["title"], page["lead"], root)}
<body>
{render_navbar(root, active, show_menu=True)}
  <div class="docs-shell">
    {render_sidebar(path, root)}
    <main id="main-content" class="doc-main">
      <article class="doc-article">
        <nav class="breadcrumbs" aria-label="Breadcrumb">
          <a href="{root}index.html">cook</a>
          <span class="sep">/</span>
          <a href="{root}docs/index.html">Docs</a>
          <span class="sep">/</span>
          <span>{html.escape(page["group"])}</span>
          <span class="sep">/</span>
          <span>{html.escape(page["title"])}</span>
        </nav>
        <h1>{html.escape(page["title"])}</h1>
        <p class="doc-lead">{html.escape(page["lead"])}</p>
        {page["body"]}
        {render_pager(idx, root)}
      </article>
    </main>
    <aside class="toc" aria-label="On this page">
      <p class="toc-title">On this page</p>
      <nav id="toc-nav" class="toc-nav"></nav>
    </aside>
  </div>
{render_footer(root)}
</body>
</html>'''

        out_file = SITE_DIR / path
        out_file.parent.mkdir(parents=True, exist_ok=True)
        out_file.write_text(out_html, encoding="utf-8")

        # Index page itself
        search_items.append({
            "title": page["title"],
            "section": f"Docs · {page['group']}",
            "url": path,
            "text": page["lead"],
            "tags": page.get("tags", ""),
        })
        # Index every h2 heading inside page with a clean word-boundary snippet
        h2_matches = list(re.finditer(r'<h2 id="([^"]+)">([^<]+)(?:<a[^>]*>#</a>)?</h2>', page["body"]))
        for i_h, m in enumerate(h2_matches):
            hid, htitle = m.group(1), html.unescape(m.group(2).strip())
            sec_end = h2_matches[i_h + 1].start() if i_h + 1 < len(h2_matches) else len(page["body"])
            raw_sec = re.sub(r'<div class="code-block">[\s\S]*?</pre>\s*</div>', ' ', page["body"][m.end():sec_end])
            raw_sec = re.sub(r'<[^>]+>', ' ', raw_sec)
            raw_sec = html.unescape(re.sub(r'\s+', ' ', raw_sec)).strip()
            if not raw_sec:
                snippet = page["lead"]
            elif len(raw_sec) > 125:
                snippet = raw_sec[:125].rsplit(' ', 1)[0].rstrip('.,;:') + '…'
            else:
                snippet = raw_sec
            search_items.append({
                "title": htitle,
                "section": f"{page['title']} ({page['group']})",
                "url": f"{path}#{hid}",
                "text": snippet,
                "tags": page.get("tags", ""),
            })
    return search_items

def build_homepage():
    root = "./"
    out = f'''{render_head("The Standalone Gen-Z Programming Language", "cook is a standalone Gen-Z programming language written in pure Rust with a real bytecode VM, built-in HTTP server, package manager, formatter, and zero dependencies.", root)}
<body>
{render_navbar(root, "home")}
  <main id="main-content">
    <section class="hero">
      <div class="page-container">
        <div class="hero-grid">
          <div>
            <h1>A meme language with a real bytecode VM.</h1>
            <p class="hero-lead">
              <code>cook</code> is a standalone Gen-Z programming language engineered in pure Rust with zero external crates — native HTTP server, closures, pattern matching, package manager, formatter, and standalone compiled executables.
            </p>
            <div class="hero-actions">
              <a href="docs/getting-started.html" class="btn btn-primary">Get Started</a>
              <a href="playground/index.html" class="btn btn-secondary">Try Playground</a>
              <a href="download/index.html" class="btn btn-secondary">Download {RELEASE_TAG}</a>
            </div>
            <div class="install-line">
              <code><span class="prompt-sigil">$</span>curl -fsSL https://ahmed-rahil.github.io/cook/install.sh | sh</code>
              <button type="button" class="btn btn-secondary btn-sm" data-copy="curl -fsSL https://ahmed-rahil.github.io/cook/install.sh | sh">Copy</button>
            </div>
          </div>

          <div>
            {code("cook", '''yoink "http"

blueprint Chef(name, aura) {
    cook roast() {
        fr me.aura >= 100 {
            yeet "${me.name} ate and left no crumbs"
        } nah {
            crashout "${me.name} is completely cooked"
        }
    }
}

http.serve(8080, cook(req, res) {
    risk {
        deadass chef = Chef(req.query.name ?? "chat", 150)
        res.json({ msg: chef.roast(), valid: nocap })
    } flop (err) {
        res.status(500).json({ error: err })
    }
})''', "server.cook")}
          </div>
        </div>

        <div class="stats-row">
          <div><div class="stat-num">0 crates</div><div class="stat-desc">Pure Rust 2021 stdlib, instant offline builds</div></div>
          <div><div class="stat-num">~790 KB–1.6 MB</div><div class="stat-desc">Compressed archives (~4.5 MB stripped native binary)</div></div>
          <div><div class="stat-num">12 modules</div><div class="stat-desc">http, fs, json, crypto, regex, testing &amp; more</div></div>
          <div><div class="stat-num">COOKBIN!</div><div class="stat-desc">Bundles apps into standalone executables</div></div>
        </div>
      </div>
    </section>

    <section class="home-section">
      <div class="page-container">
        <h2>Explore the documentation</h2>
        <p class="section-lead">Clear, searchable, multi-page docs modeled after Rust, Go, and VitePress — from your first <code>yap()</code> to VM bytecode internals.</p>
        <div class="card-grid cols-3">
          <a class="doc-card" href="docs/getting-started.html">
            <strong>Getting Started</strong>
            <span>Install cook on macOS, Linux, or Windows, run scripts, and scaffold projects with tests.</span>
          </a>
          <a class="doc-card" href="docs/tour.html">
            <strong>Language Tour</strong>
            <span>Interactive JS / Python / cook Rosetta Stone and the complete keyword dictionary.</span>
          </a>
          <a class="doc-card" href="docs/control-flow.html">
            <strong>Control Flow &amp; clock</strong>
            <span>Pattern matching with ranges, lists, OR arms, and guards plus spin/grind loops.</span>
          </a>
          <a class="doc-card" href="docs/errors.html">
            <strong>Errors &amp; Diagnostics</strong>
            <span>70/30 roasted error messages with exact carets, Levenshtein hints, and stack traces.</span>
          </a>
          <a class="doc-card" href="docs/stdlib.html">
            <strong>Standard Library</strong>
            <span>Complete reference for core globals, built-in methods, and all 12 stdlib modules.</span>
          </a>
          <a class="doc-card" href="docs/vm.html">
            <strong>Bytecode VM Internals</strong>
            <span>5-stage compiler pipeline, .cooked binary format, disassembly, and benchmarks.</span>
          </a>
        </div>
      </div>
    </section>

    <section class="home-section" style="border-bottom:none;">
      <div class="page-container">
        <h2>Errors that roast you — and actually fix the bug</h2>
        <p class="section-lead">Every compile and runtime diagnostic pairs memorable tone with exact source spans, caret underlines, error codes, and concrete fix suggestions.</p>
        {code("text", """cooked[E301]: undefined variable `scroe`
  --> <eval>:2:1
     |
   2 | yap(scroe)
     | ^
  try: did you mean `score`?
  cook trace:
    at <eval> (<eval>:2)""", "cook -e $'lowkey score = 42\\nyap(scroe)'")}
      </div>
    </section>
  </main>
{render_footer(root)}
</body>
</html>'''
    (SITE_DIR / "index.html").write_text(out, encoding="utf-8")

def build_download_page():
    root = "../"
    dl_base = f"https://github.com/Ahmed-Rahil/cook/releases/download/{RELEASE_TAG}"
    out = f'''{render_head("Download & Install", f"Download cook {RELEASE_TAG} for Linux, macOS, and Windows. Zero external dependencies, compressed release archives, standalone native binary, and VS Code extension.", root)}
<body>
{render_navbar(root, "download")}
  <main id="main-content">
    <section class="page-header">
      <div class="page-container">
        <span class="dl-badge">Latest release · {RELEASE_TAG}</span>
        <h1 style="margin-top:0.65rem;">Download &amp; Install cook</h1>
        <p>Compressed release archives are ~790 KB–1.6 MB (~4.5 MB stripped native binary with the compiler, bytecode VM, REPL, formatter, linter, test runner, and package manager built in).</p>
      </div>
    </section>

    <div class="page-container dl-layout">
      <section>
        <h2 style="font-family:var(--font-display);margin:0 0 0.75rem;">Quick Install</h2>
        <div class="tabs" data-os-tabs="true">
          <div class="tablist" role="tablist" aria-label="Install method">
            <button type="button" role="tab" id="dl-unix" data-panel="dl-unix-p" aria-selected="true">macOS / Linux</button>
            <button type="button" role="tab" id="dl-win" data-panel="dl-win-p" aria-selected="false">Windows</button>
            <button type="button" role="tab" id="dl-src" data-panel="dl-src-p" aria-selected="false">Source (Cargo)</button>
          </div>
          <div role="tabpanel" id="dl-unix-p" aria-labelledby="dl-unix" tabindex="0">
            <div class="tab-inner">
              <p>Installs to <code>~/.local/bin/cook</code>. Automatically falls back to building from source if cargo is installed.</p>
              {code("sh", "curl -fsSL https://ahmed-rahil.github.io/cook/install.sh | sh", "Terminal")}
            </div>
          </div>
          <div role="tabpanel" id="dl-win-p" aria-labelledby="dl-win" hidden="until-found">
            <div class="tab-inner">
              <p>Installs <code>cook.exe</code> to <code>%USERPROFILE%\\.cook\\bin</code> and updates your user <code>PATH</code>.</p>
              {code("powershell", "irm https://ahmed-rahil.github.io/cook/install.ps1 | iex", "PowerShell")}
            </div>
          </div>
          <div role="tabpanel" id="dl-src-p" aria-labelledby="dl-src" hidden="until-found">
            <div class="tab-inner">
              <p>Requires Rust 1.78+ (<code>Cargo.lock</code> v4). Zero external crates — builds completely offline.</p>
              {code("sh", "git clone https://github.com/Ahmed-Rahil/cook.git && cd cook && ./install.sh", "Terminal")}
            </div>
          </div>
        </div>
        <p style="font-size:0.86rem;color:var(--text-3);margin:0.5rem 0 1rem;">Homebrew tap, npm, and crates.io packages are planned once <code>v1.0.1</code> stabilizes (formula/shim templates live in <code>packaging/</code>).</p>
        {callout("note", "Building locally from this repo", '<p>Run <code>./install.sh</code> or <code>cargo build --release</code> in the repository root. Verify with <code>cook --version</code>.</p>')}
      </section>

      <section>
        <div style="display:flex;flex-wrap:wrap;align-items:baseline;justify-content:space-between;gap:0.75rem;margin-bottom:0.75rem;">
          <h2 style="font-family:var(--font-display);margin:0;">Platform Release Matrix ({RELEASE_TAG})</h2>
          <a href="{dl_base}/SHA256SUMS.txt" style="font-size:0.88rem;font-weight:500;">View full SHA256SUMS.txt &rarr;</a>
        </div>
        <div class="table-wrap">
          <table>
            <thead><tr><th>OS / Architecture</th><th>Download</th><th>Size</th><th>SHA-256 (prefix)</th></tr></thead>
            <tbody>
              <tr>
                <td>macOS Apple Silicon<br><code style="font-size:0.76em;">aarch64-apple-darwin</code></td>
                <td><a href="{dl_base}/cook-{RELEASE_TAG}-aarch64-apple-darwin.tar.gz"><code>cook-{RELEASE_TAG}-aarch64-apple-darwin.tar.gz</code></a></td>
                <td>790 KB</td>
                <td><code>34e69d7d97a6&hellip;</code></td>
              </tr>
              <tr>
                <td>Windows x86_64<br><code style="font-size:0.76em;">x86_64-pc-windows-msvc</code></td>
                <td><a href="{dl_base}/cook-{RELEASE_TAG}-x86_64-pc-windows-msvc.zip"><code>cook-{RELEASE_TAG}-x86_64-pc-windows-msvc.zip</code></a></td>
                <td>822 KB</td>
                <td><code>3bd77801f510&hellip;</code></td>
              </tr>
              <tr>
                <td>macOS Intel<br><code style="font-size:0.76em;">x86_64-apple-darwin</code></td>
                <td><a href="{dl_base}/cook-{RELEASE_TAG}-x86_64-apple-darwin.tar.gz"><code>cook-{RELEASE_TAG}-x86_64-apple-darwin.tar.gz</code></a></td>
                <td>831 KB</td>
                <td><code>af176b49b53b&hellip;</code></td>
              </tr>
              <tr>
                <td>Linux ARM64<br><code style="font-size:0.76em;">aarch64-unknown-linux-gnu</code></td>
                <td><a href="{dl_base}/cook-{RELEASE_TAG}-aarch64-unknown-linux-gnu.tar.gz"><code>cook-{RELEASE_TAG}-aarch64-unknown-linux-gnu.tar.gz</code></a></td>
                <td>1.39 MB</td>
                <td><code>dd0a8327bee4&hellip;</code></td>
              </tr>
              <tr>
                <td>Linux x86_64<br><code style="font-size:0.76em;">x86_64-unknown-linux-gnu</code></td>
                <td><a href="{dl_base}/cook-{RELEASE_TAG}-x86_64-unknown-linux-gnu.tar.gz"><code>cook-{RELEASE_TAG}-x86_64-unknown-linux-gnu.tar.gz</code></a></td>
                <td>1.56 MB</td>
                <td><code>a9530b4c7cfa&hellip;</code></td>
              </tr>
              <!-- TODO_RELEASE: replace pending musl placeholder with archive link, size, and SHA-256 after v1.0.1 builds -->
              <tr>
                <td>Linux x86_64 (static musl)<br><code style="font-size:0.76em;">x86_64-unknown-linux-musl</code></td>
                <td><span style="color:var(--text-3);font-size:0.86rem;">Builds &amp; checksums coming with <code>v1.0.1</code></span></td>
                <td>—</td>
                <td><code>pending v1.0.1</code></td>
              </tr>
            </tbody>
          </table>
        </div>
        <p style="font-size:0.86rem;color:var(--text-3);margin:0.75rem 0 0;">All archives published on <a href="https://github.com/Ahmed-Rahil/cook/releases/tag/{RELEASE_TAG}">GitHub Releases ({RELEASE_TAG})</a>. Sizes shown are compressed download archives; unpacked native binaries are ~4.5 MB on Linux x86_64.</p>
      </section>

      <section>
        <h2 style="font-family:var(--font-display);margin:0 0 0.75rem;">Editor Extension &amp; Verification</h2>
        <div class="card-grid">
          <a class="doc-card" href="../docs/editor.html">
            <strong>VS Code Extension</strong>
            <span>TextMate syntax highlighting grammar, bracket matching, and comment rules inside <code>editors/vscode/</code>.</span>
          </a>
          <a class="doc-card" href="../docs/getting-started.html">
            <strong>Verify &amp; Hello World</strong>
            <span>Run your first script, scaffold a project with <code>cook init</code>, and bundle a standalone binary.</span>
          </a>
        </div>
      </section>
    </div>
  </main>
{render_footer(root)}
</body>
</html>'''
    out_file = SITE_DIR / "download" / "index.html"
    out_file.parent.mkdir(parents=True, exist_ok=True)
    out_file.write_text(out, encoding="utf-8")

def build_playground_page():
    root = "../"
    out = f'''{render_head("Playground", "Run the real cook Rust compiler and bytecode VM compiled to WebAssembly directly in your browser — with eval, check, fmt, bytecode disassembly, and a 10M-op sandbox.", root)}
<body>
{render_navbar(root, "playground")}
  <main id="main-content" class="pg-shell">
    <div class="pg-toolbar">
      <div class="pg-presets" role="group" aria-label="Playground presets">
        <button type="button" class="pg-preset active" data-preset="hello">Hello</button>
        <button type="button" class="pg-preset" data-preset="fizzbuzz">FizzBuzz (clock)</button>
        <button type="button" class="pg-preset" data-preset="pipeline">Pipelines</button>
        <button type="button" class="pg-preset" data-preset="blueprint">Blueprint Roast</button>
        <button type="button" class="pg-preset" data-preset="stdlib">Stdlib (Crypto/Regex)</button>
        <button type="button" class="pg-preset" data-preset="bug">Bug Roast (E301)</button>
        <button type="button" class="pg-preset" data-preset="loop">Loop Guard (E309)</button>
      </div>
      <div style="display:flex;flex-wrap:wrap;gap:0.4rem;align-items:center;">
        <button type="button" class="btn btn-secondary btn-sm" id="btn-check">Check</button>
        <button type="button" class="btn btn-secondary btn-sm" id="btn-fmt">Format</button>
        <button type="button" class="btn btn-secondary btn-sm" id="btn-dis">Bytecode</button>
        <button type="button" class="btn btn-secondary btn-sm" id="btn-share">Share</button>
        <button type="button" class="btn btn-primary btn-sm" id="btn-run">Run &#9654;</button>
      </div>
    </div>

    <div class="pg-panes">
      <div class="pg-editor-wrap">
        <div class="pg-pane-head">
          <span>playground.cook</span>
          <span>Ctrl / Cmd + Enter to run</span>
        </div>
        <textarea id="pg-editor" class="pg-editor" spellcheck="false" aria-label="cook code editor"></textarea>
      </div>
      <div class="pg-output-wrap">
        <div class="pg-pane-head">
          <span id="pg-pane-label">Output · Rust VM (WASM Sandbox)</span>
          <span id="pg-status">Loading cook.wasm&hellip;</span>
        </div>
        <pre id="pg-output" class="pg-output" aria-live="polite">Initializing real cook WebAssembly bytecode VM&hellip;</pre>
      </div>
    </div>

    <div class="pg-footer-note">
      Running the <strong>real Rust <code>cook</code> compiler, checker, formatter, disassembler, and stack VM</strong> compiled to WebAssembly (<code>cook.wasm</code>) with zero <code>eval</code> / JS transpilation and a 10M-op step limit. OS-bound APIs (<code>fs</code>, <code>env</code>, <code>os.exec</code>, <code>http.serve</code>, OS threads) are sandboxed here — <a href="../download/index.html">download the native CLI</a> for full system access.
    </div>
  </main>
{render_footer(root)}
  <script src="../playground.js"></script>
  <script>
    const PRESETS = {{
      hello: `deadass who = "chat"
lowkey aura = 100

cook hype(name, pts) {{
    yeet "yo \\${{name}}, your aura is literally +\\${{pts}} no cap"
}}

yap(hype(who, aura))
yap("2 + 2 =", 2 + 2)
bet(aura == 100, "math ain't mathing")`,
      fizzbuzz: `// Pattern matching FizzBuzz using clock
spin n in 1..=16 {{
    lowkey out = clock [n % 3 == 0, n % 5 == 0] {{
        era [nocap, nocap] => "FizzBuzz (ate!)",
        era [nocap, cap]   => "Fizz",
        era [cap, nocap]   => "Buzz",
        whatever           => str(n),
    }}
    yap(out)
}}`,
      pipeline: `deadass nums = [1, 2, 3, 4, 5, 6]
deadass score = nums
    |> filter(x => x % 2 == 0)
    |> map(x => x * 10)
    |> reduce((acc, x) => acc + x, 0)

yap("even*10 sum =", score)
bet(score == 120, "pipeline broke")`,
      blueprint: `blueprint Chef(name, aura) {{
    cook roast() {{
        fr me.aura >= 100 {{
            yeet "\\${{me.name}} ate and left no crumbs"
        }} nah {{
            crashout "\\${{me.name}} is completely cooked"
        }}
    }}
}}

deadass roster = [Chef("Kai", 900), Chef("Greg", -120)]
spin c in roster {{
    risk {{
        yap(c.roast())
    }} flop (err) {{
        yap("CAUGHT:", err)
    }} periodt {{
        yap("  vibe checked.")
    }}
}}`,
      stdlib: `// Real pure-Rust stdlib modules executing inside WASM!
yoink {{ sha256, uuid }} from "crypto"
yoink "json"
yoink "regex"
yoink "time"

deadass payload = {{
    id: uuid(),
    hash: sha256("cook").slice(0, 16),
    at: time.iso(),
    mentions: regex.find_all("@\\\\\\\\w+", "shoutout @kai and @chef"),
}}
yap(json.pretty(payload))`,
      bug: `// Intentional typo to showcase E301 Levenshtein roast from the real VM!
lowkey score = 42
yap(scroe)`,
      loop: `// Real WASM sandbox step-budget test (cannot freeze your tab!)
lowkey n = 0
grind nocap {{
    n += 1
}}`
    }};

    const editor = document.getElementById("pg-editor");
    const output = document.getElementById("pg-output");
    const statusEl = document.getElementById("pg-status");
    const paneLabel = document.getElementById("pg-pane-label");
    const presetBtns = document.querySelectorAll(".pg-preset");

    async function runMode(mode) {{
      const labels = {{
        eval: "Output · Rust VM (WASM Sandbox)",
        check: "Static Check · cook check (WASM)",
        dis: "Bytecode Disassembly · cook dis (WASM)",
        fmt: "Formatter · cook fmt (WASM)",
      }};
      paneLabel.textContent = labels[mode] || labels.eval;
      statusEl.textContent = "Running…";

      const res = await window.runCookWasm(editor.value, mode);
      const ms = (res.time_ms || 0).toFixed(2);
      const bc = res.bytecode_bytes ? ` · ${{res.bytecode_bytes}} B bytecode` : "";

      if (mode === "fmt") {{
        if (res.ok) {{
          editor.value = res.output;
          output.textContent = "formatted playground.cook — clean plating, zero L's.";
          output.classList.remove("is-error");
          statusEl.textContent = `Formatted (${{ms}}ms)`;
        }} else {{
          output.textContent = res.error || "formatting failed";
          output.classList.add("is-error");
          statusEl.textContent = `Error (${{ms}}ms)`;
        }}
        return;
      }}

      if (res.ok) {{
        output.textContent = res.output || "(finished with no output — zero L's)";
        output.classList.remove("is-error");
        statusEl.textContent = `OK (${{ms}}ms${{bc}})`;
      }} else {{
        const prior = res.output ? (res.output.endsWith("\\n") ? res.output : res.output + "\\n") : "";
        output.textContent = prior + (res.error || "unknown error");
        output.classList.add("is-error");
        statusEl.textContent = `Error (${{ms}}ms${{bc}})`;
      }}
    }}

    presetBtns.forEach(btn => {{
      btn.addEventListener("click", () => {{
        presetBtns.forEach(b => b.classList.remove("active"));
        btn.classList.add("active");
        editor.value = PRESETS[btn.dataset.preset] || "";
        runMode("eval");
      }});
    }});

    document.getElementById("btn-run").addEventListener("click", () => runMode("eval"));
    document.getElementById("btn-check").addEventListener("click", () => runMode("check"));
    document.getElementById("btn-fmt").addEventListener("click", () => runMode("fmt"));
    document.getElementById("btn-dis").addEventListener("click", () => runMode("dis"));

    editor.addEventListener("input", () => {{
      presetBtns.forEach(b => b.classList.remove("active"));
    }});

    editor.addEventListener("keydown", e => {{
      if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {{
        e.preventDefault();
        runMode("eval");
      }}
    }});

    document.getElementById("btn-share").addEventListener("click", async () => {{
      const encoded = btoa(unescape(encodeURIComponent(editor.value)));
      const url = `${{location.origin}}${{location.pathname}}#code=${{encoded}}`;
      history.replaceState(null, "", `#code=${{encoded}}`);
      try {{ await navigator.clipboard.writeText(url); }} catch {{}}
      window.cookToast("Shareable snippet link copied!");
    }});

    if (location.hash.startsWith("#code=")) {{
      try {{ editor.value = decodeURIComponent(escape(atob(location.hash.slice(6)))); }}
      catch {{ editor.value = PRESETS.hello; }}
    }} else {{
      editor.value = PRESETS.hello;
    }}

    window.cookWasmReady
      .then(() => runMode("eval"))
      .catch(err => {{
        output.textContent = `cooked[WASM]: failed to load cook.wasm (${{err?.message || err}})`;
        output.classList.add("is-error");
        statusEl.textContent = "Load failed";
      }});
  </script>
</body>
</html>'''
    out_file = SITE_DIR / "playground" / "index.html"
    out_file.parent.mkdir(parents=True, exist_ok=True)
    out_file.write_text(out, encoding="utf-8")

def verify_links():
    html_files = sorted(SITE_DIR.rglob("*.html"))
    errors = []
    id_cache = {}
    for f in html_files:
        text = f.read_text(encoding="utf-8")
        id_cache[f.resolve()] = set(re.findall(r'\bid="([^"]+)"', text))
    for f in html_files:
        text = f.read_text(encoding="utf-8")
        for href in re.findall(r'href="([^"]+)"', text):
            if href.startswith(("http://", "https://", "mailto:", "data:")):
                continue
            if href == "#":
                continue
            path_part, _, frag = href.partition("#")
            target = f.resolve() if not path_part else (f.parent / path_part).resolve()
            if not target.exists():
                errors.append(f"{f.relative_to(SITE_DIR)}: broken link -> {href}")
            elif frag and target.suffix == ".html":
                if frag not in id_cache.get(target, set()) and frag != "main-content":
                    errors.append(f"{f.relative_to(SITE_DIR)}: missing anchor #{frag} in {target.relative_to(SITE_DIR)}")
    return html_files, errors

def main():
    search_items = build_docs_pages()
    search_items.insert(0, {
        "title": f"Download & Install {RELEASE_TAG}",
        "section": "Download",
        "url": "download/index.html",
        "text": "One-line installers for macOS/Linux/Windows, Cargo source build, and release archives.",
        "tags": "download install binary curl powershell cargo",
    })
    search_items.insert(1, {
        "title": "Interactive Playground",
        "section": "Playground",
        "url": "playground/index.html",
        "text": "Run cook snippets live in your browser with presets and roasted E301 diagnostics.",
        "tags": "playground try sandbox repl live E301",
    })

    build_homepage()
    build_download_page()
    build_playground_page()

    idx_js = "window.COOK_SEARCH_INDEX = " + json.dumps(search_items, indent=2) + ";\n"
    (SITE_DIR / "assets" / "search-index.js").write_text(idx_js, encoding="utf-8")

    html_files, errors = verify_links()
    print(f"Generated {len(html_files)} HTML pages + {len(search_items)} search index entries.")
    if errors:
        print("LINK ERRORS:")
        for e in errors:
            print("  -", e)
        raise SystemExit(1)
    print("All internal links and anchors verified: 0 errors!")

if __name__ == "__main__":
    main()

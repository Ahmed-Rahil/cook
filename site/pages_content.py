"""Documentation page definitions for the cook v1.0.0 multi-page docs site.
Every keyword, stdlib export, CLI flag, error code, and benchmark reflects the real Rust implementation.
"""

def code(lang, body, title=None):
    import html
    header_label = title if title else lang
    escaped = html.escape(body.strip("\n"))
    return f'''<div class="code-block">
  <div class="code-header">
    <span class="lang-tag">{html.escape(header_label)}</span>
    <button type="button" class="copy-btn">Copy</button>
  </div>
  <pre><code data-lang="{html.escape(lang)}">{escaped}</code></pre>
</div>'''

def callout(kind, title, body_html):
    return f'''<div class="callout {kind}">
  <span class="callout-title">{title}</span>
  {body_html}
</div>'''

SIDEBAR = [
    ("Start Here", [
        ("docs/index.html", "Overview"),
        ("docs/getting-started.html", "Getting Started"),
        ("docs/tour.html", "Language Tour"),
    ]),
    ("Language Guide", [
        ("docs/basics.html", "Variables & Types"),
        ("docs/control-flow.html", "Control Flow & clock"),
        ("docs/functions.html", "Functions & Pipelines"),
        ("docs/blueprints.html", "Blueprints (OOP)"),
        ("docs/errors.html", "Errors & Diagnostics"),
        ("docs/modules.html", "Modules & Concurrency"),
    ]),
    ("Reference", [
        ("docs/stdlib.html", "Standard Library"),
        ("docs/cli.html", "CLI & Packages"),
        ("docs/vm.html", "Bytecode VM"),
        ("docs/editor.html", "VS Code & Tooling"),
        ("docs/faq.html", "FAQ"),
    ]),
]

PAGES = [
    {
        "path": "docs/index.html",
        "group": "Start Here",
        "title": "Documentation",
        "lead": "Welcome to the official cook v1.0.1 documentation — a standalone Gen-Z programming language engineered in pure Rust with zero external crates.",
        "tags": "overview docs home introduction cookbook",
        "body": f'''
<h2 id="pick-your-path">Pick your path <a class="anchor" href="#pick-your-path">#</a></h2>
<div class="card-grid">
  <a class="doc-card" href="getting-started.html">
    <strong>Getting Started</strong>
    <span>Install cook in one line, run your first script, scaffold a project, and build a standalone binary.</span>
  </a>
  <a class="doc-card" href="tour.html">
    <strong>Language Tour</strong>
    <span>Side-by-side Rosetta Stone translating JavaScript and Python straight into idiomatic cook.</span>
  </a>
  <a class="doc-card" href="stdlib.html">
    <strong>Standard Library</strong>
    <span>Full reference for all 12 built-in modules: http, fs, json, crypto, regex, math, time, and more.</span>
  </a>
  <a class="doc-card" href="cli.html">
    <strong>CLI &amp; Package Manager</strong>
    <span>Every command from <code>cook init</code> and <code>cook test</code> to <code>cook build</code> and <code>cook dis</code>.</span>
  </a>
</div>

<h2 id="what-makes-cook-real">What makes cook different <a class="anchor" href="#what-makes-cook-real">#</a></h2>
<p>Most joke languages are thin regex wrappers over Python that fall apart after "Hello, World". <code>cook</code> ships the full engineering stack of a modern indie language:</p>
<ul>
  <li><strong>Zero-dependency Rust binary (~1.8 MB stripped native, ~723–886 KB compressed):</strong> Lexer, parser, static checker, formatter, bytecode compiler, stack VM, and package manager in pure Rust 2021 edition.</li>
  <li><strong>Real language features:</strong> Lexical closures with mutable upvalues, gradual type annotations, OOP <code>blueprint</code> inheritance, pattern matching (<code>clock</code>), structured <code>risk</code>/<code>flop</code>/<code>periodt</code> unwinding, and OS-thread tasks with MPSC channels.</li>
  <li><strong>Batteries included:</strong> Built-in HTTP/1.1 client and server, RFC 8259 JSON, FIPS SHA-256 / HMAC / Base64 / UUID v4, backtracking regex engine, and testing framework.</li>
  <li><strong>Standalone executables:</strong> <code>cook build app.cook -o my-app</code> bundles compiled bytecode into a self-executing binary via a <code>COOKBIN!</code> trailer.</li>
</ul>

<h2 id="quick-taste">A quick taste <a class="anchor" href="#quick-taste">#</a></h2>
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

{callout("tip", "Tip", '<p>Want to test syntax without installing? Jump straight into the <a href="../playground/index.html">interactive Playground</a> or grab a binary on the <a href="../download/index.html">Download page</a>.</p>')}
'''
    },
    {
        "path": "docs/getting-started.html",
        "group": "Start Here",
        "title": "Getting Started",
        "lead": "Install cook, run your first script, scaffold a project with tests, and compile a standalone executable in under two minutes.",
        "tags": "install setup curl powershell hello world init build repl",
        "body": f'''
<h2 id="install">1. Install cook <a class="anchor" href="#install">#</a></h2>
<div class="tabs" data-os-tabs="true">
  <div class="tablist" role="tablist" aria-label="Install platform">
    <button type="button" role="tab" id="gs-unix" data-panel="gs-unix-p" aria-selected="true">macOS / Linux</button>
    <button type="button" role="tab" id="gs-win" data-panel="gs-win-p" aria-selected="false">Windows</button>
    <button type="button" role="tab" id="gs-src" data-panel="gs-src-p" aria-selected="false">From Source</button>
  </div>
  <div role="tabpanel" id="gs-unix-p" aria-labelledby="gs-unix" tabindex="0">
    <div class="tab-inner">
      {code("sh", "curl -fsSL https://ahmed-rahil.github.io/cook/install.sh | sh", "Terminal")}
      <p>Installs to <code>~/.local/bin/cook</code>. See the <a href="../download/index.html">Download page</a> for platform release archives and SHA-256 checksums.</p>
    </div>
  </div>
  <div role="tabpanel" id="gs-win-p" aria-labelledby="gs-win" hidden="until-found">
    <div class="tab-inner">
      {code("powershell", "irm https://ahmed-rahil.github.io/cook/install.ps1 | iex", "PowerShell")}
      <p>Installs to <code>%USERPROFILE%\\.cook\\bin\\cook.exe</code> and updates your user PATH.</p>
    </div>
  </div>
  <div role="tabpanel" id="gs-src-p" aria-labelledby="gs-src" hidden="until-found">
    <div class="tab-inner">
      {code("sh", "git clone https://github.com/Ahmed-Rahil/cook.git && cd cook && ./install.sh", "Terminal")}
      <p>Requires Rust 1.78+ (<code>Cargo.lock</code> v4). Zero external crates are downloaded.</p>
    </div>
  </div>
</div>

<p>Verify the installation:</p>
{code("sh", """cook --version
cook -e "yap('ate and left no crumbs')\"""" )}

<h2 id="hello-world">2. Your first program <a class="anchor" href="#hello-world">#</a></h2>
<p>Save this as <code>hello.cook</code>:</p>
{code("cook", '''deadass who = "chat"
lowkey aura = 100

cook hype(name: str, points: int) -> str {
    yeet "yo ${name}, your aura is literally +${points} no cap"
}

yap(hype(who, aura))
bet(aura == 100, "math ain't mathing")''', "hello.cook")}

<p>Run it directly (both forms are identical):</p>
{code("sh", """cook hello.cook
cook run hello.cook""")}

<h2 id="scaffold-project">3. Scaffold a project <a class="anchor" href="#scaffold-project">#</a></h2>
<p><code>cook init</code> creates a manifest, entry file, starter test suite, README, and <code>.gitignore</code>:</p>
{code("sh", """cook init my-app
cd my-app
cook run src/main.cook
cook test
cook check .
cook fmt --check .""")}

{code("text", """my-app/
├── cook.toml          # package metadata & dependencies
├── src/
│   └── main.cook      # application entrypoint
├── tests/
│   └── main.test.cook # discovered automatically by `cook test`
├── README.md
└── .gitignore""", "Project layout")}

<h2 id="standalone-binary">4. Build a standalone binary <a class="anchor" href="#standalone-binary">#</a></h2>
<p>Ship your app as a single executable that runs without needing <code>cook</code> installed, or emit compact <code>.cooked</code> bytecode:</p>
{code("sh", """cook build src/main.cook -o my-app
./my-app

# Or compile bytecode only:
cook build src/main.cook --bytecode -o dist/main.cooked
cook dist/main.cooked""")}

<h2 id="repl">5. The Kitchen REPL <a class="anchor" href="#repl">#</a></h2>
<p>Invoke <code>cook</code> with no arguments to launch the interactive REPL. Multiline blocks auto-balance braces, and meta-commands start with a colon:</p>
{code("text", """:help        show REPL commands
:env         list user-defined variables
:dis <code>  disassemble bytecode for a snippet
:clear       reset the VM environment
:quit        exit the REPL""")}
'''
    },
    {
        "path": "docs/tour.html",
        "group": "Start Here",
        "title": "Language Tour",
        "lead": "Coming from JavaScript or Python? Translate every concept in 60 seconds with the full Rosetta Stone and keyword dictionary.",
        "tags": "rosetta stone js python comparison keywords slang vocabulary",
        "body": f'''
<h2 id="rosetta-stone">Rosetta Stone: Side by Side <a class="anchor" href="#rosetta-stone">#</a></h2>
<p>Every keyword in <code>cook</code> is a single unambiguous word so parsing stays predictable and code screenshots read immediately.</p>
<div class="tabs">
  <div class="tablist" role="tablist" aria-label="Language comparison">
    <button type="button" role="tab" id="tour-cook" data-panel="tour-cook-p" aria-selected="true">cook</button>
    <button type="button" role="tab" id="tour-js" data-panel="tour-js-p" aria-selected="false">JavaScript</button>
    <button type="button" role="tab" id="tour-py" data-panel="tour-py-p" aria-selected="false">Python</button>
  </div>
  <div role="tabpanel" id="tour-cook-p" aria-labelledby="tour-cook" tabindex="0">
    <div class="tab-inner">
      {code("cook", '''deadass users = [
    { name: "Kai", aura: 900 },
    { name: "Greg", aura: -50 },
]

cook rate(u) {
    yeet clock nocap {
        era nocap fr u.aura >= 500 => "${u.name}: HIM",
        era nocap fr u.aura >= 0   => "${u.name}: mid",
        whatever                   => "${u.name}: cooked",
    }
}

deadass labels = users |> map(u => rate(u))
spin label in labels {
    yap(label)
}''', "tour.cook")}
    </div>
  </div>
  <div role="tabpanel" id="tour-js-p" aria-labelledby="tour-js" hidden="until-found">
    <div class="tab-inner">
      {code("js", '''const users = [
    { name: "Kai", aura: 900 },
    { name: "Greg", aura: -50 },
];

function rate(u) {
    if (u.aura >= 500) return `${u.name}: HIM`;
    if (u.aura >= 0) return `${u.name}: mid`;
    return `${u.name}: cooked`;
}

const labels = users.map(u => rate(u));
for (const label of labels) {
    console.log(label);
}''', "tour.js")}
    </div>
  </div>
  <div role="tabpanel" id="tour-py-p" aria-labelledby="tour-py" hidden="until-found">
    <div class="tab-inner">
      {code("py", '''users = [
    {"name": "Kai", "aura": 900},
    {"name": "Greg", "aura": -50},
]

def rate(u):
    if u["aura"] >= 500:
        return f"{u['name']}: HIM"
    elif u["aura"] >= 0:
        return f"{u['name']}: mid"
    return f"{u['name']}: cooked"

labels = [rate(u) for u in users]
for label in labels:
    print(label)''', "tour.py")}
    </div>
  </div>
</div>

<h2 id="keyword-table">Complete Keyword Dictionary <a class="anchor" href="#keyword-table">#</a></h2>
<div class="table-wrap">
  <table>
    <thead><tr><th>cook</th><th>JavaScript</th><th>Python</th><th>Meaning</th></tr></thead>
    <tbody>
      <tr><td><code>lowkey</code></td><td><code>let</code></td><td><code>x = ...</code></td><td>Mutable variable declaration</td></tr>
      <tr><td><code>deadass</code></td><td><code>const</code></td><td><code>Final</code></td><td>Immutable constant declaration</td></tr>
      <tr><td><code>nocap</code> / <code>cap</code></td><td><code>true</code> / <code>false</code></td><td><code>True</code> / <code>False</code></td><td>Boolean literals</td></tr>
      <tr><td><code>ghost</code></td><td><code>null</code></td><td><code>None</code></td><td>Null / absent value</td></tr>
      <tr><td><code>cook</code></td><td><code>function</code></td><td><code>def</code></td><td>Declare or express a function</td></tr>
      <tr><td><code>yeet</code></td><td><code>return</code></td><td><code>return</code></td><td>Return from a function</td></tr>
      <tr><td><code>fr</code> / <code>nah fr</code> / <code>nah</code></td><td><code>if / else if / else</code></td><td><code>if / elif / else</code></td><td>Conditional branching</td></tr>
      <tr><td><code>clock</code> / <code>era</code> / <code>whatever</code></td><td><code>switch / case / default</code></td><td><code>match / case / _</code></td><td>Pattern matching</td></tr>
      <tr><td><code>spin</code> / <code>in</code></td><td><code>for ... of</code></td><td><code>for ... in</code></td><td>Iterate lists, ranges, strings, maps</td></tr>
      <tr><td><code>grind</code></td><td><code>while</code></td><td><code>while</code></td><td>While loop</td></tr>
      <tr><td><code>dip</code> / <code>skip</code></td><td><code>break</code> / <code>continue</code></td><td><code>break</code> / <code>continue</code></td><td>Loop control</td></tr>
      <tr><td><code>risk</code> / <code>flop</code> / <code>periodt</code></td><td><code>try / catch / finally</code></td><td><code>try / except / finally</code></td><td>Structured exception handling</td></tr>
      <tr><td><code>crashout</code></td><td><code>throw</code></td><td><code>raise</code></td><td>Throw a runtime error</td></tr>
      <tr><td><code>blueprint</code> / <code>me</code></td><td><code>class</code> / <code>this</code></td><td><code>class</code> / <code>self</code></td><td>OOP class definition and receiver</td></tr>
      <tr><td><code>yoink</code> / <code>from</code> / <code>as</code></td><td><code>import ... from ... as</code></td><td><code>import ... from ... as</code></td><td>Module imports</td></tr>
      <tr><td><code>drop</code></td><td><code>export</code></td><td><code>__all__</code></td><td>Module exports</td></tr>
      <tr><td><code>chill</code> / <code>holup</code></td><td><code>async</code> / <code>await</code></td><td><code>async</code> / <code>await</code></td><td>Async task functions and awaiting</td></tr>
      <tr><td><code>aint</code> / <code>and</code> / <code>or</code> / <code>is</code> / <code>isnt</code></td><td><code>! / &amp;&amp; / || / == / !=</code></td><td><code>not / and / or / == / !=</code></td><td>Readable operator aliases</td></tr>
    </tbody>
  </table>
</div>

{callout("note", "Note on built-in globals", '<p><code>yap</code>, <code>spill</code>, <code>listen</code>, <code>bet</code>, <code>len</code>, <code>range</code>, and collection helpers are standard globals rather than reserved keywords.</p>')}
'''
    },
    {
        "path": "docs/basics.html",
        "group": "Language Guide",
        "title": "Variables, Types & Interpolation",
        "lead": "Mutate with lowkey, lock with deadass, interpolate nested expressions safely, destructure containers, and annotate optional gradual types.",
        "tags": "lowkey deadass int float str bool ghost list map range interpolation destructuring spread types",
        "body": f'''
<h2 id="declarations">Declarations &amp; Immutability <a class="anchor" href="#declarations">#</a></h2>
<p><code>lowkey</code> declares a mutable binding (defaulting to <code>ghost</code> if omitted). <code>deadass</code> declares a constant that requires an initializer and rejects reassignment with <code>E202</code>.</p>
{code("cook", '''lowkey score = 0
score += 10

deadass PI = 3.14159
deadass title: str = "Kitchen v1"
lowkey empty  // implicitly `ghost`''')}

<h2 id="primitives">Primitive &amp; Numeric Literals <a class="anchor" href="#primitives">#</a></h2>
<ul>
  <li><strong>Integers:</strong> <code>42</code>, <code>1_000_000</code>, hex <code>0xFF</code>, binary <code>0b1010</code> (64-bit signed <code>i64</code>)</li>
  <li><strong>Floats:</strong> <code>3.14</code>, <code>1e10</code>, <code>2.5e-3</code> (64-bit IEEE <code>f64</code>)</li>
  <li><strong>Booleans:</strong> <code>nocap</code> (true) and <code>cap</code> (false)</li>
  <li><strong>Null:</strong> <code>ghost</code></li>
</ul>
<p>The lexer checks that a decimal dot is followed by a digit, so ranges like <code>0..10</code> and method calls like <code>1.abs()</code> always tokenize unambiguously.</p>

<h2 id="strings">Strings &amp; Interpolation <a class="anchor" href="#strings">#</a></h2>
<p>Double-quoted <code>"..."</code> and triple-quoted <code>"""..."""</code> strings interpolate <code>${{expr}}</code> using a brace-depth stack, so nested maps and strings inside <code>${{...}}</code> never break parsing. Single-quoted <code>'...'</code> strings stay raw.</p>
{code("cook", '''deadass name = "chef"
yap("yo ${name}, nested=${{ aura: 100 }.aura}")
yap('raw literal ${name}')
yap("escaped \\${name}")

deadass multi = """
hello ${name}
welcome to the kitchen
"""''')}

<h2 id="collections">Lists, Maps &amp; Ranges <a class="anchor" href="#collections">#</a></h2>
{code("cook", '''deadass base = [1, 2, 3]
deadass squad = [...base, 4, 5]          // list spread

deadass defaults = { role: "guest", active: nocap }
deadass user = { ...defaults, name: "Kai", role: "admin" }

deadass exclusive = 0..5                 // 0, 1, 2, 3, 4
deadass inclusive = 0..=5                // 0, 1, 2, 3, 4, 5

// Negative indexing & range slicing
yap(squad[-1])                           // 5
yap(squad[1..4])                         // [2, 3, 4]''')}

<h2 id="destructuring">Destructuring <a class="anchor" href="#destructuring">#</a></h2>
{code("cook", '''lowkey [first, second] = ["no cap", "fr fr"]
deadass { name, role: title } = { name: "Kai", role: "chef" }
yap(first, second, name, title)''')}

<h2 id="truthiness">Truthiness &amp; Gradual Types <a class="anchor" href="#truthiness">#</a></h2>
<p><strong>Falsy values:</strong> <code>cap</code>, <code>ghost</code>, <code>0</code>, <code>0.0</code>, <code>""</code>, empty list <code>[]</code>, and empty map <code>{{}}</code>. Every other value is truthy.</p>
<p>Optional type annotations (<code>int</code>, <code>float</code>, <code>str</code>, <code>bool</code>, <code>list</code>, <code>map</code>, <code>ghost</code>, <code>fn</code>, <code>num</code>, <code>any</code>) are verified statically by <code>cook check</code> and <code>cook --strict</code>. Passing an <code>int</code> where <code>float</code> or <code>num</code> is expected is permitted.</p>
'''
    },
    {
        "path": "docs/control-flow.html",
        "group": "Language Guide",
        "title": "Control Flow, Loops & clock",
        "lead": "Branch with fr / nah fr / nah, iterate with spin and grind, and match values, ranges, lists, and guards with clock.",
        "tags": "fr nah if else spin for grind while dip skip break continue clock era whatever match ternary nullish",
        "body": f'''
<h2 id="conditionals">Conditionals: fr / nah fr / nah <a class="anchor" href="#conditionals">#</a></h2>
<p>Parentheses around conditions are optional, while curly braces <code>{{ }}</code> are always required to prevent dangling else ambiguities.</p>
{code("cook", '''fr aura >= 500 {
    yap("actually HIM")
} nah fr aura >= 0 {
    yap("lowkey mid")
} nah {
    yap("completely cooked")
}

// Ternary & nullish coalescing
lowkey badge = aura >= 100 ? "valid" : "L"
lowkey handle = user?.handle ?? "@anon"''')}

<h2 id="operators">Operator Precedence <a class="anchor" href="#operators">#</a></h2>
<div class="table-wrap">
  <table>
    <thead><tr><th>Level</th><th>Operators</th><th>Associativity</th></tr></thead>
    <tbody>
      <tr><td>1 (lowest)</td><td><code>=</code> <code>+=</code> <code>-=</code> <code>*=</code> <code>/=</code> <code>%=</code></td><td>Right</td></tr>
      <tr><td>2</td><td><code>|&gt;</code> (pipe)</td><td>Left</td></tr>
      <tr><td>3</td><td><code>? :</code> (ternary)</td><td>Right</td></tr>
      <tr><td>4</td><td><code>??</code> (nullish coalescing)</td><td>Left</td></tr>
      <tr><td>5–6</td><td><code>||</code> / <code>or</code>, then <code>&amp;&amp;</code> / <code>and</code></td><td>Left</td></tr>
      <tr><td>7–8</td><td><code>==</code> <code>!=</code> <code>is</code> <code>isnt</code>, then <code>&lt;</code> <code>&lt;=</code> <code>&gt;</code> <code>&gt;=</code> <code>in</code></td><td>Left</td></tr>
      <tr><td>9</td><td><code>..</code> <code>..=</code> (ranges)</td><td>Non-assoc</td></tr>
      <tr><td>10–11</td><td><code>+</code> <code>-</code>, then <code>*</code> <code>/</code> <code>%</code></td><td>Left</td></tr>
      <tr><td>12</td><td><code>!</code> <code>aint</code> <code>-</code> <code>holup</code></td><td>Right</td></tr>
      <tr><td>13</td><td><code>()</code> <code>[]</code> <code>.</code> <code>?.</code> <code>?.[]</code></td><td>Left</td></tr>
    </tbody>
  </table>
</div>

<h2 id="loops">Loops: spin, grind, dip, skip <a class="anchor" href="#loops">#</a></h2>
{code("cook", '''// Range & indexed iteration
spin i in 0..8 {
    fr i == 2 { skip }    // continue
    fr i == 6 { dip }     // break
    yap(i)
}

spin idx, item in ["alpha", "beta", "gamma"] {
    yap("${idx}: ${item}")
}

// While loop
lowkey energy = 3
grind energy > 0 {
    yap("still cooking (${energy})")
    energy -= 1
}''')}

<h2 id="clock-match">Pattern Matching: clock <a class="anchor" href="#clock-match">#</a></h2>
<p><code>clock</code> works as both a statement and an expression. Arms support literals, lists (<code>[nocap, cap]</code>), OR patterns (<code>|</code>), ranges (<code>..</code>, <code>..=</code>), bindings with <code>fr</code> guards, wildcard <code>_</code>, and <code>whatever</code>.</p>
{code("cook", '''cook classify(code) {
    yeet clock code {
        era 200..=299 => "ate",
        era 404 => "ghosted",
        era 500 | 502 | 503 => "server cooked",
        era n fr n >= 400 => "client L: ${n}",
        whatever => "unknown vibe",
    }
}

// List literal patterns — FizzBuzz!
spin n in 1..=20 {
    lowkey out = clock [n % 3 == 0, n % 5 == 0] {
        era [nocap, nocap] => "FizzBuzz (ate!)",
        era [nocap, cap]   => "Fizz",
        era [cap, nocap]   => "Buzz",
        whatever           => str(n),
    }
    yap(out)
}''')}
'''
    },
    {
        "path": "docs/functions.html",
        "group": "Language Guide",
        "title": "Functions, Closures & Pipelines",
        "lead": "First-class functions with default and rest parameters, lexical closures with mutable upvalues, arrow syntax, and |> pipelines.",
        "tags": "cook yeet closure upvalue arrow lambda default rest params pipe pipeline",
        "body": f'''
<h2 id="declaring">Declaring Functions <a class="anchor" href="#declaring">#</a></h2>
<p>Top-level functions support mutual recursion. Functions implicitly return <code>ghost</code> when reaching the end of the body without <code>yeet</code>.</p>
{code("cook", '''cook greet(who = "chat") {
    yeet "yo ${who}"
}

cook sum_all(first, ...rest) {
    lowkey total = first
    spin n in rest {
        total += n
    }
    yeet total
}

bet(sum_all(1, 2, 3, 4, 5) == 15)''')}

<h2 id="arrows">Arrow &amp; Anonymous Functions <a class="anchor" href="#arrows">#</a></h2>
{code("cook", '''deadass double = x => x * 2
deadass add = (a, b) => a + b
deadass loud = cook(msg) => msg.upper() + "!"
deadass multi = (x) => {
    lowkey y = x * 2
    yeet y + 1
}''')}

<h2 id="closures">Closures &amp; Mutable Upvalues <a class="anchor" href="#closures">#</a></h2>
<p>The bytecode compiler tracks captured variables across arbitrarily nested scopes and emits <code>CloseUpvalue</code> instructions when a scope exits, preserving live mutable state on the heap.</p>
{code("cook", '''cook make_counter(start = 0) {
    lowkey n = start
    yeet cook(step = 1) {
        n += step
        yeet n
    }
}

deadass c = make_counter(10)
yap(c(), c(5), c())  // 11 16 17''')}

<h2 id="pipelines">Pipelines (|&gt;) <a class="anchor" href="#pipelines">#</a></h2>
<p>The pipe operator injects the left-hand expression as the <strong>first argument</strong> of the right-hand call (<code>x |&gt; f(a)</code> desugars to <code>f(x, a)</code>), making data transformations read top-to-bottom:</p>
{code("cook", '''deadass result = [1, 2, 3, 4, 5, 6]
    |> filter(x => x % 2 == 0)
    |> map(x => x * 10)
    |> reduce((acc, x) => acc + x, 0)

bet(result == 120)''')}
'''
    },
    {
        "path": "docs/blueprints.html",
        "group": "Language Guide",
        "title": "Blueprints (Classes & OOP)",
        "lead": "Model structured objects with blueprint, auto-assigned constructor fields, inheritance, method overriding, and static helpers.",
        "tags": "blueprint class oop me self inheritance init static methods",
        "body": f'''
<h2 id="defining">Defining a Blueprint <a class="anchor" href="#defining">#</a></h2>
<p>Calling a blueprint allocates an instance, binds positional arguments to declared fields, and invokes <code>init(...)</code> if defined. Inside non-static methods, slot 0 is always <code>me</code> (which closures can capture just like any local).</p>
{code("cook", '''blueprint User(name, aura) {
    cook badge() {
        fr me.aura >= 100 {
            yeet "${me.name} [VALID]"
        }
        yeet "${me.name} [MID]"
    }
}

deadass u = User("Kai", 900)
yap(u.badge())''')}

<h2 id="inheritance">Inheritance &amp; Static Methods <a class="anchor" href="#inheritance">#</a></h2>
<p>Use <code>: Parent</code> to inherit methods up the parent chain. Prefix a method with <code>static</code> to attach it directly to the blueprint rather than instances.</p>
{code("cook", '''blueprint Animal(name) {
    cook speak() {
        yeet "${me.name} makes noise"
    }
}

blueprint Dog(name, breed) : Animal {
    cook init(name, breed) {
        me.name = name
        me.breed = breed
    }
    cook speak() {
        yeet "${me.name} (${me.breed}) barks no cap"
    }
    static cook kingdom() {
        yeet "Animalia"
    }
}

deadass rex = Dog("Rex", "Shiba")
yap(rex.speak())       // Rex (Shiba) barks no cap
yap(Dog.kingdom())     // Animalia''')}

{callout("note", "Method binding", '<p>Accessing a method on an instance returns a <code>BoundMethod</code> with <code>me</code> bound automatically, so passing <code>u.badge</code> as a callback works cleanly.</p>')}
'''
    },
    {
        "path": "docs/errors.html",
        "group": "Language Guide",
        "title": "Errors & Diagnostics",
        "lead": "Handle failures explicitly with risk / flop / periodt / crashout, and read 70/30 roasted diagnostics with exact carets and fix suggestions.",
        "tags": "risk flop periodt crashout try catch finally throw diagnostics error codes E128 E201 E300 E301 E309 W201 levenshtein",
        "body": f'''
<h2 id="structured">risk / flop / periodt / crashout <a class="anchor" href="#structured">#</a></h2>
<p>Exceptions unwind cleanly across nested function calls. A <code>periodt</code> block is guaranteed to execute on normal exit, caught exceptions, uncaught rethrows, <code>yeet</code>, <code>dip</code>, and <code>skip</code>.</p>
{code("cook", '''cook boom() {
    crashout "kitchen on fire"
}

risk {
    boom()
} flop (err) {
    yap("caught:", err)
} periodt {
    yap("always runs, periodt")
}''')}

<p>Create typed error objects with <code>Error(message, kind?)</code> or assert invariants with <code>bet(cond, msg)</code>.</p>

<h2 id="diagnostic-anatomy">The 70/30 Diagnostic Anatomy <a class="anchor" href="#diagnostic-anatomy">#</a></h2>
<p>Every diagnostic balances 30% Gen-Z personality with 70% Rust/Gleam-grade precision: error code, exact <code>file:line:col</code> span, source line with caret underline, Levenshtein <code>try:</code> hint, and a full <code>cook trace</code> stack. Running a 2-line script (<code>lowkey score = 42</code> on line 1, <code>yap(scroe)</code> on line 2):</p>
{code("text", """cooked[E301]: undefined variable `scroe`
  --> <eval>:2:1
     |
   2 | yap(scroe)
     | ^
  try: did you mean `score`?
  cook trace:
    at <eval> (<eval>:2)""", "cook -e $'lowkey score = 42\\nyap(scroe)'")}

<h2 id="error-codes">Error Code Reference <a class="anchor" href="#error-codes">#</a></h2>
<div class="table-wrap">
  <table>
    <thead><tr><th>Range</th><th>Stage</th><th>Common Codes</th></tr></thead>
    <tbody>
      <tr><td><code>E001–E009</code></td><td>Lexer</td><td><code>E001</code> unterminated string/interpolation, <code>E002</code> unterminated block comment, <code>E003–E004</code> bad escape/unicode, <code>E005–E007</code> invalid number literal, <code>E008–E009</code> unexpected char</td></tr>
      <tr><td><code>E100–E128</code></td><td>Parser</td><td>Unexpected token, missing delimiter/<code>{{</code>, invalid assignment target (<code>E120</code>), invalid range chaining (<code>E121</code>), bad pattern in <code>era</code> arm (<code>E127</code>), parse nesting limit exceeded (<code>E128</code>)</td></tr>
      <tr><td><code>E200–E210</code></td><td>Checker / Compiler</td><td><code>E201</code> undefined var (w/ Levenshtein hint) / <code>me</code> outside method, <code>E202</code> <code>deadass</code> reassignment, <code>E203–E204</code> <code>dip</code>/<code>skip</code>/<code>yeet</code> outside context, <code>E206</code> duplicate param, <code>E207</code> gradual type mismatch</td></tr>
      <tr><td><code>E300–E309</code></td><td>Runtime VM</td><td><code>E300</code> general/sandbox runtime error, <code>E301</code> undefined global (w/ hint), <code>E302</code> division by zero, <code>E303</code> index out of bounds, <code>E304</code> arity mismatch, <code>E305</code> missing property/method, <code>E306</code> unhandled <code>crashout</code>/const write, <code>E307</code> stack overflow (512 frames), <code>E308</code> import error, <code>E309</code> sandbox 10M-op loop guard</td></tr>
      <tr><td><code>E400–E499</code></td><td>Stdlib / IO</td><td>Filesystem, JSON, regex, crypto, and network errors</td></tr>
      <tr><td><code>W201–W202</code></td><td>Warnings</td><td><code>W201</code> unused local variable (ignore with <code>_</code> prefix), <code>W202</code> unreachable statement after <code>yeet</code>/<code>dip</code>/<code>skip</code>/<code>crashout</code></td></tr>
    </tbody>
  </table>
</div>
'''
    },
    {
        "path": "docs/modules.html",
        "group": "Language Guide",
        "title": "Modules & Concurrency",
        "lead": "Share code with yoink and drop, spawn pure OS-thread tasks with spawn/holup, and pass data safely across threads with channel().",
        "tags": "yoink drop import export modules chill holup async await spawn channel threads concurrency",
        "body": f'''
<h2 id="modules">Modules: yoink &amp; drop <a class="anchor" href="#modules">#</a></h2>
<p>Modules resolve in order: built-in stdlib name, relative path (auto-appending <code>.cook</code> if needed), then <code>cook_modules/&lt;name&gt;/</code>. Modules are cached after first load with circular-import detection.</p>
{code("cook", '''// math_utils.cook
drop cook square(x) {
    yeet x * x
}
drop deadass GOLDEN = 1.618''', "math_utils.cook")}

{code("cook", '''// main.cook
yoink "json"
yoink "http" as web
yoink { sha256, uuid } from "crypto"
yoink { square } from "./math_utils.cook"

yap(square(7), sha256("cook").slice(0, 12))''', "main.cook")}

<h2 id="concurrency">Tasks: chill, holup &amp; spawn <a class="anchor" href="#concurrency">#</a></h2>
<p><code>spawn(fn, ...args)</code> serializes zero-upvalue bytecode functions onto a real OS thread running its own fresh VM, returning a <code>Task</code> handle resolved by <code>holup</code> (or <code>task.await()</code>). <code>chill cook</code> wraps async functions to return <code>Task</code> handles seamlessly even when capturing local closures.</p>
{code("cook", '''cook heavy_sum(n) {
    lowkey total = 0
    spin i in 1..=n { total += i }
    yeet total
}

chill cook quick_hi(who) {
    yeet "holup succeeded for ${who}"
}

deadass t1 = spawn(heavy_sum, 100000)
deadass t2 = spawn(heavy_sum, 200000)
deadass g = quick_hi("chat")

yap(holup t1, holup t2, holup g)''')}

<h2 id="channels">Thread-Safe Channels <a class="anchor" href="#channels">#</a></h2>
<p><code>channel()</code> creates a Rust MPSC channel supporting sendable values (primitives, strings, lists, maps, ranges, errors):</p>
{code("cook", '''deadass ch = channel()
ch.send({ event: "shipped", aura: 999 })
ch.send({ event: "went_viral", aura: 9999 })
ch.close()

yap(ch.recv())
yap(ch.recv())
yap(ch.try_recv())   // ghost once empty''')}
'''
    },
    {
        "path": "docs/stdlib.html",
        "group": "Reference",
        "title": "Standard Library",
        "lead": "Zero external crates, 12 built-in modules, core functional globals, and rich built-in type methods ready on day one.",
        "tags": "stdlib http fs path json math time env os regex crypto testing collections methods",
        "body": f'''
<h2 id="core-globals">Core Globals (No Import Required) <a class="anchor" href="#core-globals">#</a></h2>
<div class="table-wrap">
  <table>
    <thead><tr><th>Category</th><th>Functions</th></tr></thead>
    <tbody>
      <tr><td>I/O</td><td><code>yap(...args)</code>, <code>spill(...args)</code>, <code>listen(prompt?)</code></td></tr>
      <tr><td>Assertions &amp; Errors</td><td><code>bet(cond, msg?)</code>, <code>assert(...)</code>, <code>panic(msg?)</code>, <code>Error(msg, kind?)</code></td></tr>
      <tr><td>Types &amp; Formatting</td><td><code>type_of</code>, <code>len</code>, <code>str</code>, <code>int</code>, <code>float</code>, <code>bool</code>, <code>repr</code>, <code>format(tpl, ...args)</code>, <code>clone</code></td></tr>
      <tr><td>Sequences &amp; FP</td><td><code>range</code>, <code>keys</code>, <code>values</code>, <code>entries</code>, <code>push</code>, <code>pop</code>, <code>shift</code>, <code>slice</code>, <code>join</code>, <code>split</code>, <code>sort</code>, <code>reverse</code>, <code>map</code>, <code>filter</code>, <code>reduce</code>, <code>each</code>, <code>find</code>, <code>some</code>, <code>every</code>, <code>contains</code></td></tr>
      <tr><td>Runtime &amp; Concurrency</td><td><code>spawn</code>, <code>channel</code>, <code>sleep(ms)</code>, <code>exit(code)</code></td></tr>
    </tbody>
  </table>
</div>

<h2 id="modules">Built-in Modules <a class="anchor" href="#modules">#</a></h2>
<div class="table-wrap">
  <table>
    <thead><tr><th>Module</th><th>Exports &amp; Notes</th></tr></thead>
    <tbody>
      <tr><td><code>http</code></td><td><code>get</code>, <code>post</code>, <code>put</code>, <code>delete</code>, <code>request(opts)</code>, <code>serve(port, handler, opts?)</code>, <code>status_text(code)</code>. Native HTTP/1.1 via <code>std::net</code> (chunked decoding, redirects up to 5, <code>https://</code> via system <code>curl</code>). Server supports chainable <code>res.status(code).header(k, v).json(obj)</code> and <code>req.json()</code>.</td></tr>
      <tr><td><code>fs</code></td><td><code>read</code>, <code>write</code>, <code>append</code>, <code>exists</code>, <code>is_file</code>, <code>is_dir</code>, <code>rm</code>, <code>mkdir</code>, <code>ls</code>, <code>size</code>, <code>copy</code>, <code>rename</code>, <code>cwd</code>, <code>temp_dir</code></td></tr>
      <tr><td><code>path</code></td><td><code>join</code>, <code>dirname</code>, <code>basename</code>, <code>stem</code>, <code>ext</code>, <code>is_abs</code>, <code>normalize</code></td></tr>
      <tr><td><code>json</code></td><td><code>parse(str)</code>, <code>stringify(val)</code>, <code>pretty(val, indent?)</code> — full RFC 8259 with UTF-16 surrogate pairs, cycle detection, and depth guard (512).</td></tr>
      <tr><td><code>crypto</code></td><td><code>sha256</code> (FIPS 180-4), <code>hmac_sha256</code> (RFC 4231), <code>fnv1a</code>, <code>base64_encode</code>, <code>base64_decode</code>, <code>hex_encode</code>, <code>hex_decode</code>, <code>uuid()</code> (v4), <code>url_encode</code>, <code>url_decode</code></td></tr>
      <tr><td><code>regex</code></td><td><code>is_match</code>, <code>find</code>, <code>find_all</code>, <code>replace</code>, <code>replace_all</code>, <code>split</code>, <code>captures</code> — anchors, classes, quantifiers, lazy, groups, alternation, backtracking step budget.</td></tr>
      <tr><td><code>math</code></td><td><code>PI</code>, <code>E</code>, <code>TAU</code>, <code>INF</code>, <code>abs</code>, <code>floor</code>, <code>ceil</code>, <code>round</code>, <code>sqrt</code>, <code>cbrt</code>, <code>pow</code>, <code>log</code>, <code>log10</code>, <code>exp</code>, <code>sin</code>, <code>cos</code>, <code>tan</code>, <code>asin</code>, <code>acos</code>, <code>atan</code>, <code>atan2</code>, <code>min</code>, <code>max</code>, <code>clamp</code>, <code>sum</code>, <code>avg</code>, <code>rand</code>, <code>rand_int</code>, <code>seed</code>, <code>is_nan</code>, <code>is_inf</code></td></tr>
      <tr><td><code>time</code></td><td><code>now</code>, <code>now_ms</code>, <code>now_ns</code>, <code>iso</code>, <code>sleep</code>, <code>measure(fn)</code>, <code>format_duration(ms)</code></td></tr>
      <tr><td><code>env</code></td><td><code>get</code>, <code>set</code>, <code>remove</code>, <code>has</code>, <code>all</code></td></tr>
      <tr><td><code>os</code></td><td><code>platform</code>, <code>arch</code>, <code>pid</code>, <code>cpus</code>, <code>args</code>, <code>cwd</code>, <code>chdir</code>, <code>home</code>, <code>hostname</code>, <code>exec(cmd)</code>, <code>exit(code)</code></td></tr>
      <tr><td><code>testing</code></td><td><code>describe</code>, <code>test</code>, <code>skip</code>, <code>expect(val)</code> (<code>.to_be</code>, <code>.to_equal</code>, <code>.to_contain</code>, <code>.to_be_truthy</code>, <code>.to_be_falsy</code>, <code>.to_be_ghost</code>, <code>.to_be_gt</code>, <code>.to_be_lt</code>, <code>.to_throw</code>)</td></tr>
      <tr><td><code>collections</code></td><td><code>unique</code>, <code>flatten</code>, <code>chunk</code>, <code>zip</code>, <code>group_by</code>, <code>sort_by</code>, <code>count_by</code>, <code>freq</code>, <code>merge</code>, <code>pick</code>, <code>omit</code>, <code>from_entries</code></td></tr>
    </tbody>
  </table>
</div>

<h2 id="type-methods">Built-in Type Methods <a class="anchor" href="#type-methods">#</a></h2>
<ul>
  <li><strong>Str:</strong> <code>len</code>, <code>upper</code>, <code>lower</code>, <code>trim</code>, <code>trim_start</code>, <code>trim_end</code>, <code>split</code>, <code>replace</code>, <code>replace_all</code>, <code>contains</code>, <code>starts_with</code>, <code>ends_with</code>, <code>index_of</code>, <code>slice</code>, <code>chars</code>, <code>repeat</code>, <code>pad_start</code>, <code>pad_end</code>, <code>reverse</code>, <code>to_int</code>, <code>to_float</code>, <code>lines</code>, <code>words</code></li>
  <li><strong>List:</strong> <code>len</code>, <code>push</code>, <code>pop</code>, <code>shift</code>, <code>unshift</code>, <code>insert</code>, <code>remove</code>, <code>clear</code>, <code>slice</code>, <code>join</code>, <code>reverse</code>, <code>sort</code>, <code>map</code>, <code>filter</code>, <code>reduce</code>, <code>each</code>, <code>find</code>, <code>find_index</code>, <code>some</code>, <code>every</code>, <code>contains</code>, <code>index_of</code>, <code>first</code>, <code>last</code>, <code>clone</code>, <code>concat</code>, <code>flat</code>, <code>unique</code>, <code>is_empty</code></li>
  <li><strong>Map:</strong> <code>len</code>, <code>keys</code>, <code>values</code>, <code>entries</code>, <code>has</code>, <code>get</code>, <code>set</code>, <code>remove</code>, <code>clear</code>, <code>merge</code>, <code>clone</code>, <code>is_empty</code></li>
  <li><strong>Int / Float:</strong> <code>abs</code>, <code>round</code>, <code>floor</code>, <code>ceil</code>, <code>sqrt</code>, <code>pow</code>, <code>clamp</code>, <code>to_str</code>, <code>to_int</code>, <code>to_float</code></li>
  <li><strong>Task / Channel:</strong> <code>task.await()</code>, <code>task.is_done()</code>, <code>ch.send(v)</code>, <code>ch.recv()</code>, <code>ch.try_recv()</code>, <code>ch.close()</code></li>
</ul>
'''
    },
    {
        "path": "docs/cli.html",
        "group": "Reference",
        "title": "CLI & Package Manager",
        "lead": "One binary for running, formatting, checking, testing, disassembling, managing dependencies, and compiling standalone executables.",
        "tags": "cli commands init build check fmt test add install remove dis doc repl cook.toml cook.lock",
        "body": f'''
<h2 id="commands">Command Reference <a class="anchor" href="#commands">#</a></h2>
<div class="table-wrap">
  <table>
    <thead><tr><th>Command</th><th>Description</th></tr></thead>
    <tbody>
      <tr><td><code>cook</code></td><td>Launch the interactive Kitchen REPL</td></tr>
      <tr><td><code>cook &lt;file.cook&gt; [args...]</code></td><td>Run a script or <code>.cooked</code> bytecode file</td></tr>
      <tr><td><code>cook run &lt;file&gt; [args...]</code></td><td>Explicitly run a script</td></tr>
      <tr><td><code>cook -e "<code>"</code></td><td>Evaluate inline cook code</td></tr>
      <tr><td><code>cook init [name]</code></td><td>Scaffold <code>cook.toml</code>, <code>src/main.cook</code>, and <code>tests/main.test.cook</code></td></tr>
      <tr><td><code>cook build &lt;file&gt; [-o out]</code></td><td>Bundle runtime + bytecode into a standalone executable</td></tr>
      <tr><td><code>cook build &lt;file&gt; --bytecode</code></td><td>Emit a compact <code>.cooked</code> bytecode file</td></tr>
      <tr><td><code>cook check &lt;path&gt;</code></td><td>Static semantic check and gradual type lint</td></tr>
      <tr><td><code>cook fmt [--check] &lt;path&gt;</code></td><td>Auto-format <code>.cook</code> files (4-space, idempotent)</td></tr>
      <tr><td><code>cook test [path]</code></td><td>Discover and run <code>*.test.cook</code> suites</td></tr>
      <tr><td><code>cook add &lt;path|git-url&gt;</code></td><td>Install dependency into <code>cook_modules/</code>, update manifest &amp; lockfile</td></tr>
      <tr><td><code>cook install</code></td><td>Install dependencies declared in <code>cook.toml</code></td></tr>
      <tr><td><code>cook remove &lt;name&gt;</code></td><td>Remove a dependency from manifest, lockfile, and disk</td></tr>
      <tr><td><code>cook dis &lt;file.cook&gt;</code></td><td>Disassemble VM bytecode</td></tr>
      <tr><td><code>cook doc [keywords|stdlib]</code></td><td>Quick terminal reference</td></tr>
      <tr><td><code>cook --strict &lt;file&gt;</code></td><td>Fail on static checker warnings and errors before executing</td></tr>
    </tbody>
  </table>
</div>

<h2 id="manifest">cook.toml &amp; cook.lock <a class="anchor" href="#manifest">#</a></h2>
{code("toml", '''[package]
name = "my-app"
version = "0.1.0"
entry = "src/main.cook"
description = "cooked up with the cook programming language"

[dependencies]
utils = "path:../utils"
cool_pkg = "git:https://github.com/user/cool_pkg.git"''', "cook.toml")}
<p>When adding or installing dependencies, <code>cook</code> writes a deterministic <code>cook.lock</code> containing SHA-256 checksums for every resolved package.</p>
'''
    },
    {
        "path": "docs/vm.html",
        "group": "Reference",
        "title": "Bytecode VM & Internals",
        "lead": "Under the hood: the 5-stage compiler pipeline, binary .cooked format, COOKBIN! standalone trailer, and real benchmark timings.",
        "tags": "bytecode vm architecture opcodes cooked cookbin standalone benchmarks disassembler",
        "body": f'''
<h2 id="pipeline">5-Stage Compiler Pipeline <a class="anchor" href="#pipeline">#</a></h2>
<div class="pipeline-flow" aria-label="Compiler pipeline stages">
  <span class="pipe-node">src/lexer.rs</span><span class="pipe-arrow">&rarr;</span>
  <span class="pipe-node">src/parser.rs</span><span class="pipe-arrow">&rarr;</span>
  <span class="pipe-node">src/checker.rs</span><span class="pipe-arrow">&rarr;</span>
  <span class="pipe-node">src/compiler.rs</span><span class="pipe-arrow">&rarr;</span>
  <span class="pipe-node">src/vm.rs</span>
</div>
<ol>
  <li><strong>Lexer:</strong> Single-pass Unicode tokenizer with brace-depth interpolation and exact byte spans.</li>
  <li><strong>Parser:</strong> Recursive-descent + precedence-climbing producing typed ASTs in <code>src/ast.rs</code>.</li>
  <li><strong>Checker:</strong> Scope analysis, hoisting, gradual typing, Levenshtein hints, and warnings.</li>
  <li><strong>Compiler:</strong> Emits stack-based bytecode chunks with upvalue descriptors and exception handlers.</li>
  <li><strong>VM:</strong> Executes opcodes directly, manages closures, blueprints, module caching, and OS-thread tasks.</li>
</ol>

<h2 id="binary-format">Binary Formats <a class="anchor" href="#binary-format">#</a></h2>
<ul>
  <li><strong><code>.cooked</code> bytecode:</strong> Starts with 8-byte magic header <code>COOK\\x01\\x00\\x00\\x00</code>, followed by chunk name, opcode stream, per-byte line table, and deduplicated constant pool (<code>Int</code>, <code>Float</code>, <code>Str</code>, nested <code>FnProto</code>).</li>
  <li><strong>Standalone executable (<code>COOKBIN!</code>):</strong> <code>[host cook binary][.cooked payload][u64 LE payload_len][COOKBIN!]</code>. At startup, <code>src/main.rs</code> checks the trailing 16 bytes and executes the embedded payload immediately if present.</li>
</ul>

<h2 id="disassembly">Sample Disassembly <a class="anchor" href="#disassembly">#</a></h2>
{code("text", """=== chunk: examples/hello.cook (76 bytes, 11 consts) ===
0000  L2    Constant  [0] "chat"
0003  L2    DefineGlobal  [1] name (deadass)
0007  L3    Constant  [2] 100
0010  L3    DefineGlobal  [3] aura (lowkey)
0014  L5    Closure  [4] <cook hype> (0 upvals)
0017  L5    DefineGlobal  [5] hype (lowkey)
0021  L9    GetGlobal  [6] "yap"
0024  L9    GetGlobal  [5] "hype"
0027  L9    GetGlobal  [1] "name"
0030  L9    GetGlobal  [3] "aura"
0033  L9    Call  2""", "cook dis examples/hello.cook")}

<h2 id="benchmarks">Verified Release Benchmarks <a class="anchor" href="#benchmarks">#</a></h2>
<p>Measured with <code>./target/release/cook examples/benchmarks.cook</code> (LTO-enabled, pure Rust 1.100.0):</p>
<div class="table-wrap">
  <table>
    <thead><tr><th>Workload</th><th>Result</th><th>Time</th></tr></thead>
    <tbody>
      <tr><td>Recursive <code>fib(26)</code></td><td><code>121393</code></td><td><code>124.77ms</code></td></tr>
      <tr><td>Trial-division primes &le; 5000</td><td><code>669</code></td><td><code>16.71ms</code></td></tr>
      <tr><td>Binary size (stripped release, Linux x64; ~723–886 KB compressed archives)</td><td>—</td><td><code>1.8 MB</code></td></tr>
      <tr><td>Unit + integration + regression test suite (73 tests)</td><td><code>73 passed</code></td><td><code>0.16s</code></td></tr>
    </tbody>
  </table>
</div>
'''
    },
    {
        "path": "docs/editor.html",
        "group": "Reference",
        "title": "VS Code & Tooling",
        "lead": "Syntax highlighting, bracket auto-closing, comment toggling, and formatting for .cook files in VS Code.",
        "tags": "vscode extension syntax highlighting textmate grammar formatter",
        "body": f'''
<h2 id="vscode">VS Code Extension <a class="anchor" href="#vscode">#</a></h2>
<p>The repository ships a ready-to-use TextMate grammar extension in <code>editors/vscode/</code>:</p>
<ul>
  <li><code>package.json</code> — registers the <code>cook</code> language ID for <code>.cook</code> files.</li>
  <li><code>language-configuration.json</code> — line/block comments (<code>//</code>, <code>/* */</code>), bracket pairs, and auto-closing quotes.</li>
  <li><code>syntaxes/cook.tmLanguage.json</code> — highlights keywords, control flow, interpolation <code>${{...}}</code>, hex/bin/float numbers, built-ins, and operators.</li>
</ul>
{code("sh", """# Install locally into VS Code extensions directory
cp -r editors/vscode ~/.vscode/extensions/cook-lang-1.0.0""", "Terminal")}

<h2 id="formatting">Auto-Formatting <a class="anchor" href="#formatting">#</a></h2>
<p>Run <code>cook fmt</code> anywhere to apply canonical 4-space indentation, double-quoted strings, clean operator spacing, and EOF trailing newlines. Use <code>--check</code> in CI to verify formatting without modifying files:</p>
{code("sh", """cook fmt .
cook fmt --check src/""")}
'''
    },
    {
        "path": "docs/faq.html",
        "group": "Reference",
        "title": "FAQ",
        "lead": "Straight answers about cook's design, performance, typing, and standalone compilation.",
        "tags": "faq questions transpiler rust typing binaries",
        "body": '''
<h2 id="is-transpiler">Is cook just a Python or JS regex transpiler? <a class="anchor" href="#is-transpiler">#</a></h2>
<p>No. <code>cook</code> is implemented from scratch in pure Rust with zero external crates: dedicated lexer, recursive-descent/Pratt parser, static semantic checker, formatter, bytecode compiler, stack VM, package manager, and standalone binary bundler.</p>

<h2 id="real-apps">Can I build real apps with it? <a class="anchor" href="#real-apps">#</a></h2>
<p>Yes. It ships with a native HTTP/1.1 client and server (<code>yoink "http"</code>), RFC 8259 JSON, backtracking regex, FIPS SHA-256 / HMAC / Base64 / UUID v4, filesystem/path/env/os modules, OOP blueprints with inheritance, structured exception handling, OS-thread tasks, and MPSC channels.</p>

<h2 id="why-funny-errors">Why are compiler errors written with slang? <a class="anchor" href="#why-funny-errors">#</a></h2>
<p>We follow the <strong>70/30 rule</strong>: 30% personality in headers so errors are memorable and shareable, 70% Rust/Gleam-grade precision with exact line/column carets, error codes, Levenshtein hints, and full call traces.</p>

<h2 id="gradual-typing">Does cook support static types? <a class="anchor" href="#gradual-typing">#</a></h2>
<p>Yes — optionally. Annotate bindings and signatures (<code>lowkey x: int = 5</code>, <code>cook add(a: int, b: int) -&gt; int</code>) and check them with <code>cook check .</code> or <code>cook --strict app.cook</code>.</p>

<h2 id="browser-vs-cli">How does the browser Playground differ from the CLI? <a class="anchor" href="#browser-vs-cli">#</a></h2>
<p>The <a href="../playground/index.html">browser Playground</a> runs the <strong>real Rust <code>cook</code> compiler, checker, formatter, disassembler, and bytecode VM</strong> compiled to WebAssembly (<code>cook.wasm</code>) with zero JS transpilation and a 10M-op step limit. OS-bound APIs (<code>fs</code>, <code>env</code>, <code>os.exec</code>, <code>http.serve</code>, and OS threads) are sandboxed in the browser — use the native CLI for full system access and <code>cook build</code> standalone binaries.</p>
'''
    },
]

# Getting Started with `cook`

Welcome to the Kitchen. In 2 minutes you'll have `cook` installed, run your first program, spin up a live HTTP API, and compile a standalone executable.

## 1. Install `cook`

### macOS & Linux
```sh
curl -fsSL https://ahmed-rahil.github.io/cook/install.sh | sh
```

### Windows (PowerShell)
```powershell
irm https://ahmed-rahil.github.io/cook/install.ps1 | iex
```

### From Source (Rust 1.70+)
```sh
git clone https://github.com/Ahmed-Rahil/cook.git
cd cook
./install.sh
```

Verify your install:
```sh
cook --version
```

## 2. Hello, Chat

Create `hello.cook`:
```cook
deadass who = "chat"
lowkey aura = 100

yap("yo ${who}, aura is +${aura}")
bet(aura == 100, "math ain't mathing")
```

Run it:
```sh
cook hello.cook
```

## 3. Scaffold a Real Project

```sh
cook init my-app
cd my-app
cook run src/main.cook
cook test
cook fmt
cook check .
```

Generated layout:
```text
my-app/
├── cook.toml
├── src/
│   └── main.cook
├── tests/
│   └── main.test.cook
├── README.md
└── .gitignore
```

## 4. Compile a Standalone Executable

```sh
cook build src/main.cook -o my-app
./my-app
```

Your app is bundled directly with the `cook` bytecode VM using a `COOKBIN!` trailer — runs with zero dependencies.

## 5. Interactive REPL

Run `cook` with no arguments to enter the Kitchen REPL:
- `:help` — show REPL commands
- `:env` — inspect user variables
- `:dis <code>` — disassemble bytecode live
- `:clear` — reset the environment
- `:quit` — exit

#!/usr/bin/env sh
# cook programming language installer (macOS & Linux)
# Usage: curl -fsSL https://ahmed-rahil.github.io/cook/install.sh | sh
set -eu

COOK_VERSION="${COOK_VERSION:-1.0.0}"
INSTALL_DIR="${COOK_INSTALL_DIR:-$HOME/.local/bin}"
REPO="${COOK_REPO:-Ahmed-Rahil/cook}"

info()  { printf '\033[1;36m[cook]\033[0m %s\n' "$1"; }
ok()    { printf '\033[1;32m[cook]\033[0m %s\n' "$1"; }
err()   { printf '\033[1;31m[cooked]\033[0m %s\n' "$1" >&2; exit 1; }

detect_target() {
  os="$(uname -s)"
  arch="$(uname -m)"
  case "$os" in
    Linux)  os_tag="unknown-linux-gnu" ;;
    Darwin) os_tag="apple-darwin" ;;
    *)      err "unsupported OS: $os" ;;
  esac
  case "$arch" in
    x86_64|amd64)   arch_tag="x86_64" ;;
    arm64|aarch64)  arch_tag="aarch64" ;;
    *)              err "unsupported architecture: $arch" ;;
  esac
  echo "${arch_tag}-${os_tag}"
}

mkdir -p "$INSTALL_DIR"

# If executed directly from a local checkout of cook, build and install from source.
SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "${0:-.}")" 2>/dev/null && pwd || pwd)"
if [ "${0:-sh}" != "sh" ] && [ "${0:-}" != "-sh" ] && [ "${0:-}" != "bash" ] && [ -f "$SCRIPT_DIR/Cargo.toml" ] && grep -q 'name = "cook"' "$SCRIPT_DIR/Cargo.toml" 2>/dev/null; then
  command -v cargo >/dev/null 2>&1 || err "cargo not found — install Rust via https://rustup.rs"
  info "building cook v${COOK_VERSION} from local source..."
  (cd "$SCRIPT_DIR" && cargo build --release --locked 2>/dev/null || cargo build --release)
  cp "$SCRIPT_DIR/target/release/cook" "$INSTALL_DIR/cook"
  chmod +x "$INSTALL_DIR/cook"
else
  TARGET="$(detect_target)"
  ARCHIVE="cook-v${COOK_VERSION}-${TARGET}.tar.gz"
  URL="https://github.com/${REPO}/releases/download/v${COOK_VERSION}/${ARCHIVE}"
  TMP="$(mktemp -d)"
  trap 'rm -rf "$TMP"' EXIT

  if command -v curl >/dev/null 2>&1 && curl -fsSL "$URL" -o "$TMP/$ARCHIVE" 2>/dev/null; then
    info "downloaded prebuilt binary for ${TARGET}"
    tar -xzf "$TMP/$ARCHIVE" -C "$TMP"
    cp "$TMP/cook" "$INSTALL_DIR/cook"
    chmod +x "$INSTALL_DIR/cook"
  elif command -v cargo >/dev/null 2>&1; then
    info "prebuilt archive unavailable — building from source with cargo..."
    git clone --depth 1 "https://github.com/${REPO}.git" "$TMP/cook-src"
    (cd "$TMP/cook-src" && cargo build --release)
    cp "$TMP/cook-src/target/release/cook" "$INSTALL_DIR/cook"
    chmod +x "$INSTALL_DIR/cook"
  else
    err "could not download $URL and cargo is not installed."
  fi
fi

ok "installed cook to $INSTALL_DIR/cook"
case ":$PATH:" in
  *":$INSTALL_DIR:"*) ;;
  *)
    info "add this to your shell profile (~/.bashrc or ~/.zshrc):"
    printf '    export PATH="%s:$PATH"\n' "$INSTALL_DIR"
    ;;
esac

ok "let him cook! try: cook --version"

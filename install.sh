#!/usr/bin/env sh
# cook programming language installer (macOS & Linux)
# Usage: curl -fsSL https://ahmed-rahil.github.io/cook/install.sh | sh
set -eu

COOK_VERSION="${COOK_VERSION:-1.0.1}"
INSTALL_DIR="${COOK_INSTALL_DIR:-$HOME/.local/bin}"
REPO="${COOK_REPO:-Ahmed-Rahil/cook}"

info()  { printf '\033[1;36m[cook]\033[0m %s\n' "$1"; }
ok()    { printf '\033[1;32m[cook]\033[0m %s\n' "$1"; }
err()   { printf '\033[1;31m[cooked]\033[0m %s\n' "$1" >&2; exit 1; }

is_musl() {
  if command -v ldd >/dev/null 2>&1 && ldd --version 2>&1 | grep -qi musl; then
    return 0
  fi
  for _m in /lib/ld-musl-*.so*; do
    if [ -e "$_m" ]; then
      return 0
    fi
  done
  return 1
}

detect_target() {
  os="$(uname -s)"
  arch="$(uname -m)"
  case "$os" in
    Linux)
      if is_musl; then
        os_tag="unknown-linux-musl"
      else
        os_tag="unknown-linux-gnu"
      fi
      ;;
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

download() {
  _url="$1"
  _out="$2"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$_url" -o "$_out"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "$_out" "$_url"
  else
    return 127
  fi
}

verify_checksum() {
  _dir="$1"
  _archive="$2"
  _sums_url="$3"
  if [ "${COOK_SKIP_VERIFY:-0}" = "1" ]; then
    info "skipping SHA-256 verification (COOK_SKIP_VERIFY=1)"
    return 0
  fi
  _sums_file="$_dir/SHA256SUMS.txt"
  if ! download "$_sums_url" "$_sums_file" 2>/dev/null; then
    err "failed to download checksum file $_sums_url (set COOK_SKIP_VERIFY=1 to bypass)"
  fi
  _expected="$(awk -v f="$_archive" '{ name=$2; sub(/^\*/, "", name); if (name == f) { print $1 "  " f; exit } }' "$_sums_file")"
  if [ -z "$_expected" ]; then
    err "no checksum entry found for $_archive in SHA256SUMS.txt (set COOK_SKIP_VERIFY=1 to bypass)"
  fi
  printf '%s\n' "$_expected" > "$_dir/${_archive}.sha256"
  if command -v sha256sum >/dev/null 2>&1; then
    (cd "$_dir" && sha256sum -c "${_archive}.sha256") || err "SHA-256 verification failed for $_archive!"
  elif command -v shasum >/dev/null 2>&1; then
    (cd "$_dir" && shasum -a 256 -c "${_archive}.sha256") || err "SHA-256 verification failed for $_archive!"
  else
    err "neither sha256sum nor shasum found to verify checksum (set COOK_SKIP_VERIFY=1 to bypass)"
  fi
  ok "verified SHA-256 checksum for $_archive"
}

mkdir -p "$INSTALL_DIR"

# If executed directly from a local checkout of cook, build and install from source.
SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "${0:-.}")" 2>/dev/null && pwd || pwd)"
if [ "${0:-sh}" != "sh" ] && [ "${0:-}" != "-sh" ] && [ "${0:-}" != "bash" ] && [ "${0:-}" != "-bash" ] && [ -f "$SCRIPT_DIR/Cargo.toml" ] && grep -q 'name = "cook"' "$SCRIPT_DIR/Cargo.toml" 2>/dev/null; then
  command -v cargo >/dev/null 2>&1 || err "cargo not found — install Rust via https://rustup.rs"
  info "building cook v${COOK_VERSION} from local source..."
  (cd "$SCRIPT_DIR" && cargo build --release --locked 2>/dev/null || cargo build --release)
  cp "$SCRIPT_DIR/target/release/cook" "$INSTALL_DIR/cook"
  chmod +x "$INSTALL_DIR/cook"
else
  TARGET="$(detect_target)"
  ARCHIVE="cook-v${COOK_VERSION}-${TARGET}.tar.gz"
  BASE_URL="https://github.com/${REPO}/releases/download/v${COOK_VERSION}"
  URL="${BASE_URL}/${ARCHIVE}"
  SUMS_URL="${BASE_URL}/SHA256SUMS.txt"
  TMP="$(mktemp -d)"
  trap 'rm -rf "$TMP"' EXIT

  if download "$URL" "$TMP/$ARCHIVE" 2>/dev/null; then
    info "downloaded prebuilt binary for ${TARGET}"
    verify_checksum "$TMP" "$ARCHIVE" "$SUMS_URL"
    tar -xzf "$TMP/$ARCHIVE" -C "$TMP"
    cp "$TMP/cook" "$INSTALL_DIR/cook"
    chmod +x "$INSTALL_DIR/cook"
  elif command -v cargo >/dev/null 2>&1; then
    info "prebuilt archive unavailable — building v${COOK_VERSION} from source with cargo..."
    git clone --depth 1 --branch "v${COOK_VERSION}" "https://github.com/${REPO}.git" "$TMP/cook-src"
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

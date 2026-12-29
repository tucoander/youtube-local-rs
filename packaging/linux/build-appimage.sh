#!/usr/bin/env bash
# Monta o AppImage x86_64 do YouTube Local com TODOS os runtimes embutidos:
#   - youtube-local (binário Rust/eframe)
#   - runtime/bin: yt-dlp, ffmpeg (estático), deno
#   - usr/lib: libmpv.so.2 + fechamento de dependências não-sistêmicas
#
# Requisitos no sistema de build: cargo/rustc, curl, tar, xz, unzip, python3,
# ldconfig/ldd com libmpv.so.2 instalada (mpv >= 0.36). Testado em Arch Linux.
#
# Variáveis opcionais:
#   YOUTUBE_LOCAL_LIBMPV  caminho da libmpv.so.2 a embutir
#   YTDLP_BIN / FFMPEG_BIN / DENO_BIN  binários locais (pulam o download)
#   YL_CACHE_DIR / YL_OUT_DIR  diretórios de cache e saída
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PACKAGING="$(cd "$SCRIPT_DIR/.." && pwd)"
ROOT="$(cd "$PACKAGING/.." && pwd)"
CACHE="${YL_CACHE_DIR:-$PACKAGING/.cache}"
OUT="${YL_OUT_DIR:-$PACKAGING/out}"
APPDIR="${YL_APPDIR:-$PACKAGING/AppDir}"
VERSION="$(sed -n 's/^version *= *"\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)"
ARCH="${ARCH:-x86_64}"
APPIMAGE="$OUT/youtube-local-$VERSION-$ARCH.AppImage"

export ARCH
mkdir -p "$CACHE" "$OUT"

die() {
    echo "erro: $*" >&2
    exit 1
}

fetch() {
    local url="$1" dest="$2"
    if [ -s "$dest" ]; then
        return
    fi
    echo "baixando $url"
    curl -fL --retry 3 --retry-delay 2 -o "$dest.part" "$url"
    mv "$dest.part" "$dest"
}

# ---------------------------------------------------------------------------
# 1. Binário da aplicação
# ---------------------------------------------------------------------------
echo "== compilando release"
cargo build --release --manifest-path "$ROOT/Cargo.toml"
BIN="$ROOT/target/release/youtube-local"
[ -x "$BIN" ] || die "binário não encontrado em $BIN"

# ---------------------------------------------------------------------------
# 2. Runtimes auxiliares (yt-dlp, ffmpeg, deno)
# ---------------------------------------------------------------------------
if [ -n "${YTDLP_BIN:-}" ]; then
    YTDLP="$YTDLP_BIN"
else
    YTDLP="$CACHE/yt-dlp_linux"
    fetch "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux" "$YTDLP"
    chmod +x "$YTDLP"
fi
[ -x "$YTDLP" ] || die "yt-dlp não encontrado/executável: $YTDLP"

if [ -n "${FFMPEG_BIN:-}" ]; then
    FFMPEG="$FFMPEG_BIN"
else
    FFMPEG="$CACHE/ffmpeg"
    if [ ! -x "$FFMPEG" ]; then
        TARBALL="$CACHE/ffmpeg-static-linux64-gpl.tar.xz"
        # BtbN publishes a stable rolling URL for a static x86_64 build. Some
        # mirrors return an HTML error page with HTTP 200, so validate the
        # archive before extracting it.
        if [ -s "$TARBALL" ] && ! tar -tJf "$TARBALL" >/dev/null 2>&1; then
            rm -f "$TARBALL"
        fi
        fetch "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linux64-gpl.tar.xz" "$TARBALL"
        tar -tJf "$TARBALL" >/dev/null 2>&1 ||
            die "o download do ffmpeg não produziu um arquivo tar.xz válido"
        EXTRACT="$CACHE/ffmpeg-extract"
        rm -rf "$EXTRACT"
        mkdir -p "$EXTRACT"
        tar -xJf "$TARBALL" -C "$EXTRACT" --wildcards '*/bin/ffmpeg'
        FOUND="$(find "$EXTRACT" -type f -name ffmpeg | head -1)"
        [ -n "$FOUND" ] || die "não foi possível extrair o ffmpeg estático"
        install -m 755 "$FOUND" "$FFMPEG"
    fi
fi
[ -x "$FFMPEG" ] || die "ffmpeg não encontrado/executável: $FFMPEG"

if [ -n "${DENO_BIN:-}" ]; then
    DENO="$DENO_BIN"
else
    DENO="$CACHE/deno"
    if [ ! -x "$DENO" ]; then
        ZIP="$CACHE/deno-linux.zip"
        fetch "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-unknown-linux-gnu.zip" "$ZIP"
        EXTRACT="$CACHE/deno-extract"
        rm -rf "$EXTRACT"
        mkdir -p "$EXTRACT"
        unzip -q -o "$ZIP" -d "$EXTRACT"
        install -m 755 "$EXTRACT/deno" "$DENO"
    fi
fi
[ -x "$DENO" ] || die "deno não encontrado/executável: $DENO"

# ---------------------------------------------------------------------------
# 3. libmpv.so.2 + dependências
# ---------------------------------------------------------------------------
LIBMPV="${YOUTUBE_LOCAL_LIBMPV:-}"
if [ -z "$LIBMPV" ]; then
    LIBMPV="$(ldconfig -p 2>/dev/null | awk '/libmpv\.so\.2 .*x86-64/ {print $NF; exit}' || true)"
fi
[ -n "$LIBMPV" ] && [ -e "$LIBMPV" ] ||
    die "libmpv.so.2 não encontrada; instale o mpv (>= 0.36) ou defina YOUTUBE_LOCAL_LIBMPV"

# ---------------------------------------------------------------------------
# 4. Montagem do AppDir
# ---------------------------------------------------------------------------
echo "== montando AppDir em $APPDIR"
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/lib/youtube-local/runtime/bin" \
    "$APPDIR/usr/share/applications" "$APPDIR/usr/share/icons/hicolor/scalable/apps"

install -m 755 "$BIN" "$APPDIR/usr/bin/youtube-local"
install -m 755 "$YTDLP" "$APPDIR/usr/lib/youtube-local/runtime/bin/yt-dlp"
install -m 755 "$FFMPEG" "$APPDIR/usr/lib/youtube-local/runtime/bin/ffmpeg"
install -m 755 "$DENO" "$APPDIR/usr/lib/youtube-local/runtime/bin/deno"

# libmpv com o nome que a aplicação dlopen'a, sem symlinks.
cp -L "$LIBMPV" "$APPDIR/usr/lib/libmpv.so.2"
bash "$SCRIPT_DIR/bundle-libs.sh" "$APPDIR/usr/lib" "$LIBMPV"

# Ícone e .desktop
cp "$PACKAGING/youtube-local.svg" "$APPDIR/youtube-local.svg"
cp "$PACKAGING/youtube-local.svg" "$APPDIR/usr/share/icons/hicolor/scalable/apps/youtube-local.svg"
python3 "$PACKAGING/icon.py" 256 "$APPDIR/youtube-local.png"
cp "$APPDIR/youtube-local.png" "$APPDIR/.DirIcon"
cp "$SCRIPT_DIR/youtube-local.desktop" "$APPDIR/youtube-local.desktop"
cp "$SCRIPT_DIR/youtube-local.desktop" "$APPDIR/usr/share/applications/youtube-local.desktop"

cat >"$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
RUNTIME="$HERE/usr/lib/youtube-local/runtime/bin"
export PATH="$RUNTIME:$PATH"
export LD_LIBRARY_PATH="$HERE/usr/lib:${LD_LIBRARY_PATH:-}"
exec "$HERE/usr/bin/youtube-local" "$@"
EOF
chmod 755 "$APPDIR/AppRun"

# ---------------------------------------------------------------------------
# 5. appimagetool + AppImage final
# ---------------------------------------------------------------------------
APPIMAGETOOL="${APPIMAGETOOL:-$CACHE/appimagetool-$ARCH.AppImage}"
if [ ! -x "$APPIMAGETOOL" ]; then
    fetch "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$ARCH.AppImage" "$APPIMAGETOOL"
    chmod +x "$APPIMAGETOOL"
fi

echo "== gerando $APPIMAGE"
rm -f "$APPIMAGE"
# APPIMAGE_EXTRACT_AND_RUN permite rodar o appimagetool sem FUSE (containers/CI).
APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGETOOL" --no-appstream "$APPDIR" "$APPIMAGE"
chmod +x "$APPIMAGE"

echo "== pronto: $APPIMAGE ($(du -h "$APPIMAGE" | cut -f1))"

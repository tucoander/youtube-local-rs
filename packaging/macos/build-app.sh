#!/usr/bin/env bash
# Monta o "YouTube Local.app" e o .dmg no macOS (x86_64 ou arm64, build nativo).
#
# Requisitos: macOS 11+, Xcode Command Line Tools (cargo, otool,
# install_name_tool, codesign, iconutil, hdiutil, ditto), python3, unzip e
# Homebrew com os pacotes deno e mpv (instalados automaticamente se faltarem).
# O ffmpeg é baixado como binário estático porque a fórmula do Homebrew pode
# compilar todas as dependências do zero em runners Intel.
# O yt-dlp é baixado como binário standalone (yt-dlp_macos).
#
# Layout gerado:
#   YouTube Local.app/Contents/MacOS/youtube-local
#   YouTube Local.app/Contents/Resources/runtime/bin/{yt-dlp,ffmpeg,deno}
#   YouTube Local.app/Contents/Resources/runtime/lib/libmpv.2.dylib + deps
#   YouTube Local.app/Contents/Resources/AppIcon.icns
#
# Variáveis opcionais: YL_CACHE_DIR, YL_OUT_DIR.
set -euo pipefail

if [ "$(uname -s)" != "Darwin" ]; then
    echo "erro: este script deve ser executado no macOS" >&2
    exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PACKAGING="$(cd "$SCRIPT_DIR/.." && pwd)"
ROOT="$(cd "$PACKAGING/.." && pwd)"
CACHE="${YL_CACHE_DIR:-$PACKAGING/.cache}"
OUT="${YL_OUT_DIR:-$PACKAGING/out}"
VERSION="$(sed -n 's/^version *= *"\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)"
ARCH="$(uname -m)"
APP="$OUT/YouTube Local.app"
RES="$APP/Contents/Resources"
RUNTIME="$RES/runtime"
BIN_DIR="$RUNTIME/bin"
LIB_DIR="$RUNTIME/lib"
ZIP="$OUT/youtube-local-$VERSION-macos-$ARCH.zip"
DMG="$OUT/youtube-local-$VERSION-macos-$ARCH.dmg"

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
# 1. Dependências de build
# ---------------------------------------------------------------------------
command -v brew >/dev/null 2>&1 || die "Homebrew é necessário (https://brew.sh)"
command -v python3 >/dev/null 2>&1 || die "python3 é necessário para gerar o ícone"
command -v unzip >/dev/null 2>&1 || die "unzip é necessário para extrair o ffmpeg"
for formula in deno mpv; do
    if ! brew list --versions "$formula" >/dev/null 2>&1; then
        echo "== instalando $formula via Homebrew"
        brew install "$formula"
    fi
done
BREW_PREFIX="$(brew --prefix)"
DENO="$BREW_PREFIX/opt/deno/bin/deno"
LIBMPV="$BREW_PREFIX/opt/mpv/lib/libmpv.2.dylib"
[ -x "$DENO" ] || die "deno não encontrado em $DENO"
[ -e "$LIBMPV" ] || die "libmpv.2.dylib não encontrada em $LIBMPV"

# Baixa um build estático por arquitetura, sem depender da fórmula ffmpeg do
# Homebrew (que não tem bottle para alguns runners Intel e pode levar mais de
# uma hora compilando x265 e outras dependências).
FFMPEG="$CACHE/ffmpeg"
if [ ! -x "$FFMPEG" ]; then
    case "$ARCH" in
        x86_64)
            FFMPEG_ARCHIVE="$CACHE/ffmpeg-macos-x86_64-9.1.zip"
            FFMPEG_URL="https://evermeet.cx/ffmpeg/ffmpeg-9.1.zip"
            ;;
        arm64)
            FFMPEG_ARCHIVE="$CACHE/ffmpeg-macos-arm64-release.zip"
            FFMPEG_URL="https://ffmpeg.martin-riedl.de/redirect/latest/macos/arm64/release/ffmpeg.zip"
            ;;
        *)
            die "arquitetura macOS não suportada para o ffmpeg: $ARCH"
            ;;
    esac
    fetch "$FFMPEG_URL" "$FFMPEG_ARCHIVE"
    unzip -tq "$FFMPEG_ARCHIVE" >/dev/null ||
        die "o download do ffmpeg não produziu um zip válido"
    FFMPEG_EXTRACT="$CACHE/ffmpeg-extract"
    rm -rf "$FFMPEG_EXTRACT"
    mkdir -p "$FFMPEG_EXTRACT"
    unzip -q "$FFMPEG_ARCHIVE" -d "$FFMPEG_EXTRACT"
    FOUND="$(find "$FFMPEG_EXTRACT" -type f -name ffmpeg | head -1)"
    [ -n "$FOUND" ] || die "não foi possível extrair o ffmpeg estático"
    install -m 755 "$FOUND" "$FFMPEG"
fi
[ -x "$FFMPEG" ] || die "ffmpeg não encontrado/executável: $FFMPEG"

YTDLP="$CACHE/yt-dlp_macos"
fetch "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos" "$YTDLP"
chmod +x "$YTDLP"

# ---------------------------------------------------------------------------
# 2. Binário da aplicação
# ---------------------------------------------------------------------------
echo "== compilando release"
cargo build --release --manifest-path "$ROOT/Cargo.toml"
APP_BIN="$ROOT/target/release/youtube-local"
[ -x "$APP_BIN" ] || die "binário não encontrado em $APP_BIN"

# ---------------------------------------------------------------------------
# 3. Estrutura do .app
# ---------------------------------------------------------------------------
echo "== montando $APP"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$BIN_DIR" "$LIB_DIR"
install -m 755 "$APP_BIN" "$APP/Contents/MacOS/youtube-local"
install -m 755 "$YTDLP" "$BIN_DIR/yt-dlp"
install -m 755 "$DENO" "$BIN_DIR/deno"
install -m 755 "$FFMPEG" "$BIN_DIR/ffmpeg"
cp -L "$LIBMPV" "$LIB_DIR/libmpv.2.dylib"
chmod u+w "$LIB_DIR/libmpv.2.dylib"

cat >"$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>YouTube Local</string>
    <key>CFBundleDisplayName</key><string>YouTube Local</string>
    <key>CFBundleIdentifier</key><string>app.youtubelocal.desktop</string>
    <key>CFBundleVersion</key><string>$VERSION</string>
    <key>CFBundleShortVersionString</key><string>$VERSION</string>
    <key>CFBundleExecutable</key><string>youtube-local</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSPrincipalClass</key><string>NSApplication</string>
</dict>
</plist>
EOF

# Ícone .icns a partir do mesmo desenho usado no Linux/Windows.
ICONSET="$CACHE/AppIcon.iconset"
rm -rf "$ICONSET"
mkdir -p "$ICONSET"
python3 "$PACKAGING/icon.py" 16 "$ICONSET/icon_16x16.png"
python3 "$PACKAGING/icon.py" 32 "$ICONSET/icon_16x16@2x.png"
python3 "$PACKAGING/icon.py" 32 "$ICONSET/icon_32x32.png"
python3 "$PACKAGING/icon.py" 64 "$ICONSET/icon_32x32@2x.png"
python3 "$PACKAGING/icon.py" 128 "$ICONSET/icon_128x128.png"
python3 "$PACKAGING/icon.py" 256 "$ICONSET/icon_128x128@2x.png"
python3 "$PACKAGING/icon.py" 256 "$ICONSET/icon_256x256.png"
python3 "$PACKAGING/icon.py" 512 "$ICONSET/icon_256x256@2x.png"
python3 "$PACKAGING/icon.py" 512 "$ICONSET/icon_512x512.png"
python3 "$PACKAGING/icon.py" 1024 "$ICONSET/icon_512x512@2x.png"
iconutil -c icns "$ICONSET" -o "$RES/AppIcon.icns"

# ---------------------------------------------------------------------------
# 4. libmpv.2.dylib + dependências não-sistêmicas em runtime/lib
#    (nomes de instalação reescritos para @loader_path; depois assinatura ad-hoc)
# ---------------------------------------------------------------------------
QUEUE=()
QIDX=0

resolve_dep() {
    # $1 = dependência como impressa por otool -L; $2 = pasta do arquivo que depende
    local dep="$1" owner_dir="$2" base cand
    case "$dep" in
        /usr/lib/* | /System/Library/* | /Library/*) return 1 ;;
        /opt/* | /usr/local/*)
            [ -e "$dep" ] && printf '%s\n' "$dep" && return 0
            return 1
            ;;
        @loader_path/*)
            cand="$owner_dir/${dep#@loader_path/}"
            [ -e "$cand" ] && printf '%s\n' "$cand" && return 0
            ;;
        @rpath/* | @executable_path/*)
            base="$(basename "$dep")"
            for cand in "$owner_dir/$base" "$BREW_PREFIX/lib/$base" "$LIB_DIR/$base"; do
                [ -e "$cand" ] && printf '%s\n' "$cand" && return 0
            done
            cand="$(find "$BREW_PREFIX" -name "$base" -type f 2>/dev/null | head -1 || true)"
            [ -n "$cand" ] && printf '%s\n' "$cand" && return 0
            ;;
    esac
    return 1
}

rewrite_deps() {
    # $1 = arquivo dentro do .app; $2 = prefixo para os nomes reescritos
    local file="$1" prefix="$2" owner_dir dep resolved dest base
    owner_dir="$(cd "$(dirname "$file")" && pwd)"
    while IFS= read -r dep; do
        [ -n "$dep" ] || continue
        case "$dep" in
            /usr/lib/* | /System/Library/* | /Library/*) continue ;;
        esac
        base="$(basename "$dep")"
        resolved="$(resolve_dep "$dep" "$owner_dir" || true)"
        if [ -z "$resolved" ]; then
            echo "aviso: dependência não encontrada para $file: $dep" >&2
            continue
        fi
        dest="$LIB_DIR/$base"
        if [ ! -f "$dest" ]; then
            cp -L "$resolved" "$dest"
            chmod u+w "$dest"
            QUEUE+=("$dest")
        fi
        install_name_tool -change "$dep" "$prefix/$base" "$file"
    done < <(otool -L "$file" | tail -n +2 | awk '{print $1}')
}

drain_queue() {
    while [ "$QIDX" -lt "${#QUEUE[@]}" ]; do
        rewrite_deps "${QUEUE[$QIDX]}" "@loader_path"
        QIDX=$((QIDX + 1))
    done
}

rewrite_deps "$LIB_DIR/libmpv.2.dylib" "@loader_path"
drain_queue
install_name_tool -id "@loader_path/libmpv.2.dylib" "$LIB_DIR/libmpv.2.dylib"

for bin in "$BIN_DIR/ffmpeg" "$BIN_DIR/deno" "$BIN_DIR/yt-dlp"; do
    rewrite_deps "$bin" "@loader_path/../lib"
    drain_queue
    codesign --force --sign - "$bin" >/dev/null 2>&1 || true
done
for lib in "$LIB_DIR"/*.dylib; do
    codesign --force --sign - "$lib" >/dev/null 2>&1 || true
done
echo "== bibliotecas embutidas em runtime/lib: $(ls "$LIB_DIR" | wc -l | tr -d ' ')"

# Assinatura ad-hoc do bundle inteiro (obrigatória para executar no Apple Silicon).
codesign --force --deep --sign - "$APP" >/dev/null 2>&1 || true

# ---------------------------------------------------------------------------
# 5. Zip e DMG
# ---------------------------------------------------------------------------
echo "== compactando $ZIP"
rm -f "$ZIP"
ditto -c -k --sequesterRsrc --keepParent "$APP" "$ZIP"

echo "== gerando $DMG"
DMG_ROOT="$CACHE/dmg-root"
rm -rf "$DMG_ROOT"
mkdir -p "$DMG_ROOT"
cp -R "$APP" "$DMG_ROOT/"
ln -s /Applications "$DMG_ROOT/Applications"
rm -f "$DMG"
hdiutil create -volname "YouTube Local" -srcfolder "$DMG_ROOT" -ov -format UDZO "$DMG" >/dev/null

echo "== pronto:"
echo "   $APP"
echo "   $ZIP"
echo "   $DMG"

#!/usr/bin/env bash
# Copia para DEST o fechamento de dependências compartilhadas (via `ldd`) das
# bibliotecas/binários informados, poupando bibliotecas que devem vir do
# sistema hospedeiro (glibc, drivers gráficos, servidores de áudio, stack
# desktop). Uso interno dos scripts de empacotamento.
set -euo pipefail

if [ "$#" -lt 2 ]; then
    echo "uso: $0 DESTINO BIBLIOTECA_OU_BINARIO..." >&2
    exit 2
fi

dest="$1"
shift
mkdir -p "$dest"

# Bibliotecas que NÃO devem ser embutidas: precisam casar com o kernel, os
# drivers ou a sessão gráfica/áudio do usuário.
is_excluded() {
    case "$1" in
        ld-linux* | libc.so* | libm.so* | libmvec.so* | libdl.so* | libpthread.so* | \
            librt.so* | libresolv.so* | libnsl.so* | libutil.so* | libgcc_s.so* | \
            libGL.so* | libGLX.so* | libGLdispatch.so* | libOpenGL.so* | libEGL.so* | \
            libGLES*.so* | libglapi.so* | libdrm.so* | libgbm.so* | libvulkan.so* | \
            libva*.so* | libvdpau.so* | libOpenCL.so* | libnvidia*.so* | libcuda.so* | \
            libX11*.so* | libxcb*.so* | libXau.so* | libXdmcp.so* | libXext.so* | \
            libXfixes.so* | libXi.so* | libXrandr.so* | libXrender.so* | libXss.so* | \
            libXtst.so* | libXxf86vm.so* | libXpresent.so* | libXv.so* | libxkbcommon*.so* | \
            libwayland-*.so* | libasound.so* | libpulse*.so* | libdbus-1.so* | \
            libsystemd.so* | libudev.so* | libselinux.so* | libmount.so* | libblkid.so* | \
            libffi.so* | libexpat.so* | libfontconfig.so* | libfreetype.so* | \
            libharfbuzz.so* | libpng16.so* | libjpeg.so* | libz.so* | libbz2.so* | \
            liblzma.so*)
            return 0
            ;;
    esac
    return 1
}

declare -A seen=()
queue=("$@")

while [ "${#queue[@]}" -gt 0 ]; do
    current="${queue[0]}"
    queue=("${queue[@]:1}")
    while IFS= read -r line; do
        soname="$(awk '{print $1}' <<<"$line")"
        target="$(awk '{ if ($2 == "=>") print $3; else print $1 }' <<<"$line")"
        case "$soname" in
            linux-vdso.so* | "") continue ;;
            /*) soname="$(basename "$soname")" ;;
        esac
        if [ "$target" = "not" ]; then
            echo "aviso: dependência não resolvida: $line" >&2
            continue
        fi
        [ -e "$target" ] || continue
        if is_excluded "$soname"; then
            continue
        fi
        if [ -z "${seen[$soname]:-}" ]; then
            seen[$soname]=1
            cp -L "$target" "$dest/$soname"
            queue+=("$target")
        fi
    done < <(ldd "$current" 2>/dev/null || true)
done

echo "bibliotecas embutidas em $dest: ${#seen[@]}"

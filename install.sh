#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="$HOME/.local/bin"
DESKTOP_DIR="$HOME/.local/share/applications"
ICON_BASE_DIR="$HOME/.local/share/icons/hicolor"
DESKTOP_TEMPLATE="$REPO_ROOT/assets/monkeyshell.desktop"
[[ -f "$DESKTOP_TEMPLATE" ]] || DESKTOP_TEMPLATE="$REPO_ROOT/monkeyshell.desktop"
SET_DEFAULT=0

usage() {
    echo "Uso: install.sh [--set-default]"
    echo "  --set-default  Configura MonkeyShell como terminal predeterminado de GNOME con gsettings."
    echo "                 No usa sudo. x-terminal-emulator requiere sudo y se muestra, no se ejecuta."
}

exec_path_for_desktop() {
    local path="$1"
    if [[ "$path" =~ ^[A-Za-z0-9/._+-]+$ ]]; then
        printf '%s' "$path"
    else
        path="${path//\\/\\\\\\\\}"
        path="${path//\"/\\\\\"}"
        path="${path//\`/\\\\\`}"
        path="${path//\$/\\\\\$}"
        printf '"%s"' "$path"
    fi
}

render_desktop() {
    local bin="$1" template="${2:-$DESKTOP_TEMPLATE}" exec_path line
    exec_path="$(exec_path_for_desktop "$bin")"
    while IFS= read -r line || [[ -n "$line" ]]; do
        if [[ "$line" == Exec=monkeyshell ]]; then
            printf 'Exec=%s\n' "$exec_path"
        elif [[ "$line" == "Exec=monkeyshell "* ]]; then
            printf 'Exec=%s %s\n' "$exec_path" "${line#Exec=monkeyshell }"
        else
            printf '%s\n' "$line"
        fi
    done < "$template"
}

set_default_terminal() {
    local bin="$1"
    if ! command -v gsettings >/dev/null 2>&1; then
        echo "gsettings no está disponible; no se cambió el terminal predeterminado." >&2
        return 0
    fi
    if gsettings set org.gnome.desktop.default-applications.terminal exec "$bin" \
        && gsettings set org.gnome.desktop.default-applications.terminal exec-arg "-e"; then
        echo "Terminal predeterminado de GNOME: $bin (Ctrl+Alt+T en Ubuntu y las aplicaciones que consultan esa clave)."
    else
        echo "No se pudo escribir org.gnome.desktop.default-applications.terminal." >&2
    fi
}

print_default_hints() {
    local bin="$1"
    echo
    echo "Terminal predeterminado (opcional, no se hace solo):"
    echo "  Sin sudo, solo GNOME:   ./install.sh --set-default"
    echo "  Con sudo, para x-terminal-emulator (Debian/Ubuntu); ejecútalo tú si quieres:"
    echo "    sudo update-alternatives --install /usr/bin/x-terminal-emulator x-terminal-emulator $bin 50"
    echo "    sudo update-alternatives --set x-terminal-emulator $bin"
}

main() {
    local arg
    for arg in "$@"; do
        case "$arg" in
            --set-default) SET_DEFAULT=1 ;;
            -h|--help) usage; return 0 ;;
            *) echo "Opción desconocida: $arg" >&2; usage >&2; return 2 ;;
        esac
    done

    if [[ "$(uname -s)" != "Linux" ]]; then
        echo "MonkeyShell solo soporta Linux/GNOME/Wayland." >&2
        return 1
    fi

    if [[ "${XDG_SESSION_TYPE:-}" != "wayland" ]]; then
        echo "Advertencia: XDG_SESSION_TYPE no es 'wayland' (es '${XDG_SESSION_TYPE:-desconocido}')." >&2
        echo "MonkeyShell apunta a GNOME/Wayland; puede fallar en X11 u otros compositores." >&2
    fi

    local PREBUILT="$REPO_ROOT/monkeyshell"
    if [[ ! -f "$PREBUILT" ]] && ! command -v cargo >/dev/null 2>&1; then
        echo "Falta cargo/rustup. Instálalo primero: https://rustup.rs" >&2
        return 1
    fi

    local FONT_FAMILIES
    FONT_FAMILIES="$(fc-list : family 2>/dev/null || true)"
    if ! grep -qi "nerd font" <<<"$FONT_FAMILIES"; then
        echo "Advertencia: no se detectó ninguna Nerd Font instalada." >&2
        echo "MonkeyShell usa 'JetBrainsMono Nerd Font Mono' por defecto; instálala o cambia font_family en la config." >&2
    fi

    local BINARY
    if [[ -f "$PREBUILT" && -x "$PREBUILT" ]]; then
        BINARY="$PREBUILT"
    else
        echo "Compilando MonkeyShell en modo release (puede tardar varios minutos)..."
        cd "$REPO_ROOT"
        cargo build --release
        BINARY="$REPO_ROOT/target/release/monkeyshell"
    fi

    mkdir -p "$BIN_DIR" "$DESKTOP_DIR"
    install -m 755 "$BINARY" "$BIN_DIR/monkeyshell"

    local size_dir size_name
    for size_dir in "$REPO_ROOT"/assets/icons/hicolor/*/apps; do
        size_name="$(basename "$(dirname "$size_dir")")"
        mkdir -p "$ICON_BASE_DIR/$size_name/apps"
        install -m 644 "$size_dir/monkeyshell.png" "$ICON_BASE_DIR/$size_name/apps/monkeyshell.png"
    done

    render_desktop "$BIN_DIR/monkeyshell" > "$DESKTOP_DIR/monkeyshell.desktop"

    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database "$DESKTOP_DIR" 2>/dev/null || true
    fi
    local ICON_THEME_DIR="$HOME/.local/share/icons/hicolor"
    if [ -f "$ICON_THEME_DIR/index.theme" ] && command -v gtk-update-icon-cache >/dev/null 2>&1; then
        gtk-update-icon-cache -f "$ICON_THEME_DIR" 2>/dev/null || true
    else
        rm -f "$ICON_THEME_DIR/icon-theme.cache"
        touch "$ICON_THEME_DIR"
    fi

    local LEGACY_CONFIG="$HOME/.config/monkeycode"
    local NEW_CONFIG="$HOME/.config/monkeyshell"
    if [[ -d "$LEGACY_CONFIG" && ! -e "$NEW_CONFIG" ]]; then
        cp -r "$LEGACY_CONFIG" "$NEW_CONFIG"
        [[ -f "$NEW_CONFIG/monkeycode.toml" ]] && mv "$NEW_CONFIG/monkeycode.toml" "$NEW_CONFIG/monkeyshell.toml"
        echo "Config copiada de $LEGACY_CONFIG a $NEW_CONFIG (la original no se borra)."
    fi
    rm -f "$BIN_DIR/monkeycode" "$DESKTOP_DIR/monkeycode.desktop" "$ICON_BASE_DIR"/*/apps/monkeycode.png

    echo "Listo. Binario en $BIN_DIR/monkeyshell, búscalo en el lanzador de apps como MonkeyShell."
    echo "Para actualizar: vuelve a correr este script desde la versión nueva."

    if [[ "$SET_DEFAULT" == 1 ]]; then
        set_default_terminal "$BIN_DIR/monkeyshell"
    fi
    print_default_hints "$BIN_DIR/monkeyshell"
}

if [[ "${BASH_SOURCE[0]}" == "${0}" ]]; then
    main "$@"
fi

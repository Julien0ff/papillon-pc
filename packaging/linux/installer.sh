#!/bin/sh
# Installe Papillon PC pour l'utilisateur actuel, sans droits d'administrateur.
#   ./installer.sh              installer ou mettre à jour
#   ./installer.sh --supprimer  retirer l'application (les données restent)
set -eu
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
share=${XDG_DATA_HOME:-$HOME/.local/share}
bin=$HOME/.local/bin
entry=$share/applications/papillon-pc.desktop
icons=$share/icons/hicolor

refresh() {
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q "$share/applications" || true
    command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -qtf "$icons" || true
}

if [ "${1:-}" = "--supprimer" ]; then
    rm -f "$bin/papillon-pc" "$entry" "$icons/scalable/apps/papillon-pc.svg" "$icons/512x512/apps/papillon-pc.png"
    refresh
    echo "Papillon PC est retiré. Tes données restent dans $share/papillon-pc."
    exit 0
fi

# L'écriture à côté puis le renommage permettent de mettre à jour une appli ouverte
mkdir -p "$bin"
install -m 755 "$here/papillon-pc" "$bin/.papillon-pc.nouveau"
mv -f "$bin/.papillon-pc.nouveau" "$bin/papillon-pc"
install -Dm 644 "$here/papillon-pc.svg" "$icons/scalable/apps/papillon-pc.svg"
install -Dm 644 "$here/papillon-pc.png" "$icons/512x512/apps/papillon-pc.png"
mkdir -p "$share/applications"
# Le chemin complet évite de dépendre du PATH
awk -v program="$bin/papillon-pc" '/^Exec=/ { print "Exec=\"" program "\""; next } { print }' \
    "$here/papillon-pc.desktop" >"$entry"
refresh
echo "Papillon PC est installé : cherche-le dans le menu des applications."
if command -v ldd >/dev/null 2>&1 && ldd "$bin/papillon-pc" | grep -q "not found"; then
    echo "Il manque des bibliothèques à ton système :"
    ldd "$bin/papillon-pc" | grep "not found"
fi

#!/bin/sh
# Installe l'hôte natif Rust pour Chromium (Google Chrome et Chromium).
# Usage : ./install.sh <ID de l'extension> [adresse du pont TCP]
#   ./install.sh abcdefghijklmnopabcdefghijklmnop
#   ./install.sh abcdefghijklmnopabcdefghijklmnop 127.0.0.1:9766
# Sans adresse, le pont écoute sur 127.0.0.1:8766 (8765 reste à
# desktop-observe). Chrome lance l'hôte sans arguments : une adresse
# personnalisée passe par un petit lanceur qui exporte BROWSER_OBSERVE_ADDR.
set -eu

ID="${1:-}"
ADDR="${2:-}"
if [ -z "$ID" ]; then
  echo "Usage : ./install.sh <ID-extension> [adresse, ex. 127.0.0.1:8766]"
  echo "L'ID se trouve sur chrome://extensions, sous la carte browser-observe."
  exit 1
fi

cd "$(dirname "$0")"
cargo build --release
BIN="$PWD/target/release/browser-observe-host"
TARGET="$BIN"

if [ -n "$ADDR" ]; then
  DIR="$HOME/.local/share/browser-observe"
  mkdir -p "$DIR"
  TARGET="$DIR/host.sh"
  cat > "$TARGET" <<EOF
#!/bin/sh
BROWSER_OBSERVE_ADDR="$ADDR" exec "$BIN" "\$@"
EOF
  chmod +x "$TARGET"
fi

for d in "$HOME/.config/google-chrome/NativeMessagingHosts" \
         "$HOME/.config/chromium/NativeMessagingHosts"; do
  mkdir -p "$d"
  cat > "$d/com.octave.browser_observe.json" <<EOF
{
  "name": "com.octave.browser_observe",
  "description": "browser-observe : observe le DOM en texte pour un agent",
  "path": "$TARGET",
  "type": "stdio",
  "allowed_origins": ["chrome-extension://$ID/"]
}
EOF
done

echo "Hôte installé : $TARGET"
echo "Recharge l'extension dans chrome://extensions : le service worker ouvre"
echo "le pont TCP sur ${ADDR:-127.0.0.1:8766}. Chaque connexion commence par"
echo "{\"type\":\"auth\",\"token\":\"...\"} (jeton : ~/.local/share/browser-observe/token)."
echo "Le popup marche toujours : clique l'icône sur une page."

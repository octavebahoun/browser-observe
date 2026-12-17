#!/bin/sh
# Installe l'hôte natif Rust pour Chromium (Google Chrome et Chromium).
# Usage : ./install.sh <ID de l'extension, visible sur chrome://extensions>
set -eu

ID="${1:-}"
if [ -z "$ID" ]; then
  echo "Usage : ./install.sh <ID-extension>"
  echo "L'ID se trouve sur chrome://extensions, sous la carte browser-observe."
  exit 1
fi

cd "$(dirname "$0")"
cargo build --release
BIN="$PWD/target/release/browser-observe-host"

for d in "$HOME/.config/google-chrome/NativeMessagingHosts" \
         "$HOME/.config/chromium/NativeMessagingHosts"; do
  mkdir -p "$d"
  cat > "$d/com.octave.browser_observe.json" <<EOF
{
  "name": "com.octave.browser_observe",
  "description": "browser-observe : observe le DOM en texte pour un agent",
  "path": "$BIN",
  "type": "stdio",
  "allowed_origins": ["chrome-extension://$ID/"]
}
EOF
done

echo "Hôte installé : $BIN"
echo "Recharge l'extension dans chrome://extensions, puis clique son icône sur une page."

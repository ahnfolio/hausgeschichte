#!/bin/sh
# Schreibt packaging/FREMDLIZENZEN.txt neu (liegt jedem fertigen Paket bei). Nötig, wenn sich in
# Cargo.lock Bausteine ändern.
#   cargo install --locked cargo-about --features cli
#   packaging/lizenzen/erzeugen.sh
set -eu
cd "$(dirname "$0")/../.."
ZIEL=packaging/FREMDLIZENZEN.txt
RUST=$(mktemp)
trap 'rm -f "$RUST"' EXIT
cargo about generate -c packaging/lizenzen/about.toml -m crates/app/Cargo.toml \
  packaging/lizenzen/rust.hbs -o "$RUST"
cat packaging/lizenzen/kopf.txt "$RUST" \
  | sed 's/&quot;/"/g; s/&#x27;/'"'"'/g; s/&lt;/</g; s/&gt;/>/g; s/&amp;/\&/g' | tr -d '\r' > "$ZIEL"
echo "Geschrieben: $ZIEL"

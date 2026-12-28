#!/usr/bin/env bash
set -euo pipefail

PICKUP_DAYS="${PICKUP_DAYS:-14}"
OUTLETS="ign,pc-gamer,eurogamer,gamespot,gamesradar,rock-paper-shotgun,polygon,destructoid,vg247,push-square,nintendo-life,easy-allies,shacknews,metro-gamecentral,hobby-consolas,playstation-lifestyle,fextralife,tom-s-guide"

echo "==> Outlet review pickup (days=${PICKUP_DAYS})"
python3 scripts/pickup_outlet_reviews.py --db sourcecritic.db --days "$PICKUP_DAYS"

echo "==> Discover recent window"
python3 scripts/discover_recent.py --db sourcecritic.db

echo "==> Validate and recover (feed outlets)"
python3 scripts/validate_review_content.py --outlets="$OUTLETS" --write
python3 scripts/recover_review_urls.py --outlets="$OUTLETS" --write

echo "==> Tag review platforms"
cargo run --release --bin tag_review_platforms -- .

echo "==> Recompute scores"
SOURCECRITIC_DB=sourcecritic.db cargo run --release --bin recompute

echo "==> Convert covers"
python3 scripts/convert_covers.py

echo "==> Export static site"
SOURCECRITIC_DB=sourcecritic.db \
SOURCECRITIC_PICKUP=0 \
SOURCECRITIC_SKIP_DISCOVERY=1 \
  cargo run --release --bin export_static -- dist

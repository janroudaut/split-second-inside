#!/usr/bin/env bash
# Publish out/preview/ on cmos: ss.research.philament.club (public, viewer behind a password) and ss.preview.research.philament.club (VPN only).
#   tools/preview/deploy.sh          sync the site, (re)create the container and the proxy route
#   SITE_ONLY=1 tools/preview/deploy.sh   sync the site only
# Certificate: DNS-01 wildcard issued with lego, see CERT_DIR. Never copied into a repo.
set -euo pipefail

SERVER="${SERVER:-root@philament.club}"
HOST=ss.preview.research.philament.club
PUBLIC_HOST=ss.research.philament.club
REMOTE=/opt/ss-preview
CERT_DIR="${CERT_DIR:-$HOME/.local/share/ss-preview-certs/prod/certificates}"
CERT_NAME=_.preview.research.philament.club
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SRC="$HERE/../../out/preview"
PROXY_CERTS=/var/lib/docker/volumes/kamal-proxy-config/_data/custom-certs

[[ -f "$SRC/index.html" && -f "$SRC/viewer/index.html" ]] || { echo "build first: build_hub.py and export_viewer.py" >&2; exit 1; }

ssh "$SERVER" "mkdir -p $REMOTE/site"
rsync -a --delete ${EXCLUDE_FULL:+--exclude=/viewer-full} --exclude=export.log --exclude="*.gz" --partial --bwlimit=3000 --timeout=120 --info=stats1 "$SRC/" "$SERVER:$REMOTE/site/"
# gzip_static serves these without compressing per request; the viewer data stays on-the-fly
ssh "$SERVER" bash -s <<EOF
cd $REMOTE/site
find . -type f \( -name '*.md' -o -name '*.js' -o -name '*.css' -o -name '*.html' -o -name xref.json \) ! -path './viewer/*' ! -path './viewer-full/*' ! -name '*.gz' | while read -r f; do
  if [ "\$f" -nt "\$f.gz" ]; then nice gzip -9 -k -f "\$f"; fi
done
EOF
[[ "${SITE_ONLY:-0}" == 1 ]] && exit 0

scp -q "$HERE/ss-preview.nginx.conf" "$SERVER:$REMOTE/nginx.conf"
ssh "$SERVER" "umask 077; mkdir -p $PROXY_CERTS"
scp -q "$CERT_DIR/$CERT_NAME.crt" "$SERVER:$PROXY_CERTS/ss-preview.crt"
scp -q "$CERT_DIR/$CERT_NAME.key" "$SERVER:$PROXY_CERTS/ss-preview.key"

ssh "$SERVER" bash -s <<EOF
set -euo pipefail
chown -R 1001:1001 $PROXY_CERTS
chmod 700 $PROXY_CERTS; chmod 600 $PROXY_CERTS/ss-preview.key; chmod 644 $PROXY_CERTS/ss-preview.crt

[ -s $REMOTE/viewer.htpasswd ] || { echo "missing $REMOTE/viewer.htpasswd (viewer password, kept on the server only)" >&2; exit 1; }
docker rm -f ss-preview >/dev/null 2>&1 || true
docker run -d --name ss-preview --restart unless-stopped --network kamal \
  --log-driver journald --log-opt tag=ss-preview \
  -v $REMOTE/site:/usr/share/nginx/html:ro \
  -v $REMOTE/nginx.conf:/etc/nginx/conf.d/default.conf:ro \
  -v $REMOTE/viewer.htpasswd:/etc/nginx/viewer.htpasswd:ro nginx:alpine >/dev/null

# the route lives only in the kamal-proxy-config volume: replay this script if it is ever recreated
docker exec kamal-proxy kamal-proxy deploy ss-preview \
  --target ss-preview:80 --host $HOST \
  --health-check-path /healthz --tls \
  --tls-certificate-path /home/kamal-proxy/.config/kamal-proxy/custom-certs/ss-preview.crt \
  --tls-private-key-path /home/kamal-proxy/.config/kamal-proxy/custom-certs/ss-preview.key
docker exec kamal-proxy kamal-proxy deploy ss-public \
  --target ss-preview:80 --host $PUBLIC_HOST \
  --health-check-path /healthz --tls
docker exec kamal-proxy kamal-proxy list
EOF

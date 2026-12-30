#!/usr/bin/env bash
# Copies the built stylesheets and scripts of Kimai (AGPL-3.0) from its
# container image to static/build, and the pictures of the first steps
# (unDraw) to static/wizard. The logo and the icons are not copied,
# because "Kimai" and its logo are trademarks.
set -euo pipefail

# The image `apache` of 2.78.0: Docker Hub has no tag for this version.
image="${KIMAI_IMAGE:-kimai/kimai2@sha256:c4d8358f14a17d3388bbbcc6e5e19ab3a884076557dce1004eae04b48473cc81}"
target="$(cd "$(dirname "$0")/.." && pwd)/static"

container="$(docker create "$image")"
trap 'docker rm "$container" >/dev/null' EXIT
mkdir -p "$target"
for folder in build wizard; do
    docker cp "$container:/opt/kimai/public/$folder" "$target/"
done
echo "The assets are in $target/build and $target/wizard."

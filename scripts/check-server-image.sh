#!/usr/bin/env bash
# Checks that an image of the server has this version, and that it starts with a new volume and answers.
# usage: check-server-image.sh <image> <version>
set -euo pipefail

found=$(docker run --rm "$1" --version)
[[ "$found" == "y3p-server $2" ]] || { echo "::error::The image has $found, not $2"; exit 1; }

id=$(docker run --detach --read-only --volume /data "$1")
for _ in {1..20}; do
  if docker exec "$id" /y3p-server health; then exit 0; fi
  sleep 1
done
docker logs "$id"
echo "::error::The server does not answer"
exit 1

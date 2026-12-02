#!/usr/bin/env bash
# Make apt survive an outage of the runner's default Ubuntu mirrors.
# Usage: ./scripts/ci/harden-apt.sh   (run before the first `apt-get update`)
#
# GitHub's Ubuntu runners fetch packages through the mirror list in
# /etc/apt/apt-mirrors.txt, which starts with a mirror in the runner's own cloud
# region. When that mirror and archive.ubuntu.com are down, every apt step fails
# however often the job is re-run. Putting the Azure mirror first and allowing
# retries lets apt fall through to a mirror that still answers.
set -euo pipefail

mirror_list=/etc/apt/apt-mirrors.txt
fallback=http://azure.archive.ubuntu.com/ubuntu/

if [ -f "$mirror_list" ] && ! grep -qF "$fallback" "$mirror_list"; then
    sudo sed -i "1i $fallback" "$mirror_list"
fi

echo 'Acquire::Retries "5";' | sudo tee /etc/apt/apt.conf.d/80-retries >/dev/null

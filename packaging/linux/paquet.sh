#!/bin/sh
# Fabrique dist/ à partir de target/release/papillon-pc : une archive, et les paquets
# .deb, .rpm et Arch si nfpm est là (go install github.com/goreleaser/nfpm/v2/cmd/nfpm@v2.49.2).
set -eu
cd "$(dirname -- "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
name=papillon-pc-$version-linux-x86_64
work=target/paquet
rm -rf "$work"
mkdir -p "$work/$name" dist
cp target/release/papillon-pc packaging/linux/papillon-pc.desktop packaging/linux/installer.sh LICENSE "$work/$name/"
cp packaging/icone.svg "$work/$name/papillon-pc.svg"
cp packaging/icone-512.png "$work/$name/papillon-pc.png"
tar -C "$work" --owner=0 --group=0 -czf "dist/$name.tar.gz" "$name"
echo "dist/$name.tar.gz"

command -v nfpm >/dev/null 2>&1 || exit 0
for kind in deb rpm archlinux; do
    VERSION=$version nfpm package --config packaging/linux/nfpm.yaml --packager "$kind" --target dist/
done

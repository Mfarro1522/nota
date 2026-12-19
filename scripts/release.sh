#!/usr/bin/env bash
# Prepara una versión nueva de nota: actualiza Cargo.toml y Cargo.lock,
# crea el commit "release: vX.Y.Z" y el tag anotado vX.Y.Z.
# No hace push; al terminar imprime el comando para subirlo.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if [[ $# -ne 1 ]]; then
    echo "Uso: scripts/release.sh X.Y.Z" >&2
    exit 1
fi

VERSION="$1"

if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "Error: la versión '$VERSION' no tiene el formato semver X.Y.Z (por ejemplo, 0.2.0)." >&2
    exit 1
fi

TAG="v$VERSION"

if [[ -n "$(git status --porcelain)" ]]; then
    echo "Error: el árbol de trabajo tiene cambios sin confirmar. Haz commit o guarda los cambios antes de preparar una release." >&2
    exit 1
fi

if git rev-parse -q --verify "refs/tags/$TAG" >/dev/null; then
    echo "Error: el tag '$TAG' ya existe." >&2
    exit 1
fi

# Cambia solo la primera línea `version = "..."` de Cargo.toml (la del [package]).
sed -i "0,/^version = \".*\"/s//version = \"$VERSION\"/" Cargo.toml

if ! grep -q "^version = \"$VERSION\"" Cargo.toml; then
    echo "Error: no se pudo actualizar la versión en Cargo.toml." >&2
    exit 1
fi

echo "Actualizando Cargo.lock..."
if ! cargo update -p nota --offline; then
    echo "Aviso: cargo update --offline falló; probando cargo generate-lockfile --offline..." >&2
    if ! cargo generate-lockfile --offline; then
        echo "Aviso: sin actualización offline; usando cargo check para actualizar el lock." >&2
        cargo check
    fi
fi

git add Cargo.toml Cargo.lock
if ! git diff --cached --quiet -- Cargo.lock; then
    :
else
    echo "Aviso: Cargo.lock no cambió." >&2
fi

git commit -m "release: $TAG"
git tag -a "$TAG" -m "nota $VERSION"

echo
echo "Commit y tag '$TAG' creados. No se ha hecho push."
echo "Para publicar la release, ejecuta:"
echo "    git push origin HEAD $TAG"

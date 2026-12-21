# Instrucciones para agentes

## Releases

- Siempre que realices cambios en el repositorio (especialmente tras confirmar/hacer commit y push), **pregunta al usuario si desea lanzar una nueva release** para que la app (AppImage / Gear Lever) se actualice.
- Si el usuario confirma:
  1. Asegúrate de que el árbol de trabajo esté limpio (`git status`).
  2. Usa `scripts/release.sh X.Y.Z` (semver: patch para fixes/ajustes pequeños, minor para nuevas funciones) para actualizar `Cargo.toml` y `Cargo.lock`, crear el commit `release: vX.Y.Z` y el tag anotado `vX.Y.Z`.
  3. Publica con `git push origin HEAD vX.Y.Z`. El workflow `.github/workflows/release.yml` exige que el tag coincida exactamente con la versión en `Cargo.toml`.

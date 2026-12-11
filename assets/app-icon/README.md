# Vwrite app icon

The Vwrite logo: a white "W" with a fountain-pen nib on a blue rounded tile. The files keep the
upstream WordCraft file names so the build and packaging scripts pick them up unchanged.

- `wordcraft-1024.png`: 1024 px full-bleed master (transparent outside the rounded tile).
- `wordcraft.ico`: Windows icon (16–256 px), embedded in the exe by `apps/wordcraft/build.rs`.
- `wordcraft.icns`, `wordcraft-macos-512.png`: macOS icons.
- `hicolor/<size>/apps/ai.storyteller.wordcraft.png` and `hicolor/scalable/...svg`: Linux icon theme.
- The `*-nightly*` files are copies of the stable icon.

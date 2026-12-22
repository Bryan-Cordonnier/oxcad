# Oxcad

Logiciel de CAO libre (GPL-3.0) en Rust, « IA d'abord » : une pièce est un texte `.part`.

    oxcad build examples/equerre.part --stl equerre.stl

- Étude : `ETUDE-ARCHITECTURE.md`. Règles entre crates : `docs/CONTRACTS.md`.
- Compilation et tests, sur la VM : `python3 tools/vm/compil.py cargo test --workspace`
- Dépendance système : OpenCascade 7.8 (Debian 13 : voir les paquets dans `tools/vm/Containerfile`).

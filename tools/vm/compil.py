"""Build Oxcad on the VM, never on the PC. Run from any Oxcad worktree (its folder name must start with "oxcad"):

    python3 tools/vm/compil.py cargo test --workspace

Untracked files are not sent: `git add` them first. Fetch a build product (path relative to the target folder) with
the shared script: python3 <compil-distant.py> --debian recuperer debug/oxcad <destination>

This reuses the send / follow / reattach code of Atmosphere's compil-distant.py and the shared VM queue, only with
our own runner (compil-oxcad) and image. The flock keeps Oxcad to one build at a time, before taking a queue slot.
"""
import importlib.util, os, secrets, sys, time

SHARED = os.environ.get("COMPIL_DISTANT", os.path.expanduser(
    "~/projets/atmosphere/base/projet/outils-agents/compil-distant.py"))
VM = "/var/mnt/travail/oxcad"

if len(sys.argv) < 2:
    sys.exit(__doc__)
sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("compil_distant", SHARED)
shared = importlib.util.module_from_spec(spec)
spec.loader.exec_module(shared)
depot, tree, commit, _ = shared.envoyer()
ticket = f"{tree}-{time.strftime('%Y%m%d-%H%M%S')}-{secrets.token_hex(3)}"
sys.exit(shared.executer(["flock", "-o", f"{VM}/verrou", "env", f"COMPIL_REEL={VM}/compil-oxcad",
                          "compil", depot, tree, commit, *sys.argv[1:]], ticket))

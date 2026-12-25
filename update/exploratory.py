"""cmf-watch-utils with the emulator's exploratory mode on: accesses to devices it does not model are logged and skipped.

The update progress screen needs it, it writes a display engine register that the emulator lacks.
"""
import sys

from cmf_watch_utils import cli
from cmf_watch_utils.emu import vm

strict = vm.run_env


def run_env(args, model, *rest):
    env = strict(args, model, *rest)
    env[model.env_prefix + "EXPLORATORY"] = "1"
    return env


vm.run_env = run_env
sys.exit(cli.main(sys.argv[1:]))

"""Compatibility entry point for the matched all-pairs Strategy fitter."""
try:
    from tools.ach_multiregime_all_pairs import *  # noqa: F401,F403
    from tools.ach_multiregime_all_pairs import main
except ModuleNotFoundError:
    from ach_multiregime_all_pairs import *  # noqa: F401,F403
    from ach_multiregime_all_pairs import main


if __name__ == '__main__':
    main()

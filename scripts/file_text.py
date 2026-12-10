from functools import lru_cache


@lru_cache(maxsize=None)
def read(path):
    return path.read_text()

import sys


def shown(code):
    parts = [code.co_code.hex(), repr(code.co_names), repr(code.co_varnames), str(code.co_flags)]
    parts.append(getattr(code, "co_exceptiontable", b"").hex())
    for own in code.co_consts:
        parts.append(shown(own) if hasattr(own, "co_code") else f"{type(own).__name__} {own!r}")
    return "\n".join(parts)


with open(sys.argv[1], "rb") as file:
    print(shown(compile(file.read(), "x", "exec", dont_inherit=True)))

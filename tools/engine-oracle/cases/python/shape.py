"""Written by hand; the right answers stand in shape.functions."""


class Table:
    limit = 1 if True else 2

    @wrap(lambda f: f if f else None)
    async def add(self, a=1 if True else 2):
        if a > 1 and a < 9 or a == 20 or a == 21:
            return 1
        elif a == 3:
            return 2
        else:
            if a == 4:
                return 3
        return 4


def arms(x):
    match x:
        case 1 | 2:
            return 1
        case [a, b] if a and b:
            return 2
        case _ if x:
            return 3
        case (other):
            pass
    match x:
        case 1:
            pass
        case str() as text:
            pass


def loops(rows):
    for row in rows:
        while row:
            row = [a for b in row if b if not b for a in b]
        else:
            pass
    assert rows and 1 < 2 < 3
    with rows:
        return {k: v for k, v in rows}


def guarded():
    try:
        if True: pass
    except ValueError:
        for _ in ():
            if _: pass
    except (KeyError, OSError):
        pass
    else:
        pass
    finally:
        while False: pass


def outer(flag):
    @wrap(1 if flag else 2)
    def inner():
        return flag or None

    class Local:
        size = 1 if flag else 2

        def method(self): ...

    return lambda a=flag and 1: (
        a if a
        else inner
    )


def ordered(a=lambda: 1, *, b=lambda: 1 if a else 2) -> (lambda: a or 1):
    return {1: lambda: a, (lambda: a and 1): 2} if (lambda: a or b or 1) else 3

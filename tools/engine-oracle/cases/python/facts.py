"""Doc."""
import os, os.path as p
from ..pack.sub import (
    one,
    two as t,
)
from . import *


class Point(Base):
    type Pair = tuple[int, "int"]


def calls(a):
    a.b.c(1, *a, key=0x1F, **a)
    super().run(
        "x" 'y',
    )
    (a
     .b)(1.5)
    a[0]()
    f"{a!r:>{10}} {a.f('z')}" "tail"
    rb"raw"
    if True: Point(None)
    @a.mark("m")
    def g(): """In."""

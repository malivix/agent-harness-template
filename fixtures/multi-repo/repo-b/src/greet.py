"""Prints nothing; exits non-zero when the greeting is wrong."""
import sys


def greet(name):
    return "hello, " + name


if __name__ == "__main__":
    sys.exit(0 if greet("b") == "hello, b" else 1)

"""Produce a local tool report from exact schema bytes and synthetic examples.

Call avro(writer, reader) or rejected(writer, reader, example) from a trusted
step with the optional reference library installed. Pass bytes, never URLs.
A single accepted example cannot prove that all messages are compatible.
"""
from decimal import Decimal
import hashlib
import json
import math
import warnings
from importlib.metadata import version

_AVRO = "1.12.1"
_JSON = "4.25.1"


def _object(pairs):
    result = dict(pairs)
    if len(result) != len(pairs):
        raise ValueError("duplicate key")
    return result


def _precise(word):
    value = float(word)
    if not math.isfinite(value) or Decimal.from_float(value) != Decimal(word):
        raise ValueError("number needs more precision")
    return value


def _load(raw, *, schema=True, local=False):
    if not isinstance(raw, bytes) or len(raw) > 8 << 20:
        raise ValueError("expected bounded bytes")
    try:
        value = json.loads(
            raw.decode("utf-8"), object_pairs_hook=_object,
            parse_float=_precise if local else float,
        )
    except (ValueError, RecursionError):
        raise ValueError("invalid input") from None
    if schema and not isinstance(value, dict):
        raise ValueError("expected an object schema")
    todo = [value]
    while todo:
        current = todo.pop()
        if isinstance(current, dict):
            if local and {"$ref", "$dynamicRef", "$recursiveRef"}.intersection(current):
                raise ValueError("references are unsupported in the example check")
            todo.extend(current.values())
        elif isinstance(current, list):
            todo.extend(current)
        elif isinstance(current, float) and not math.isfinite(current):
            raise ValueError("nonfinite number")
    return value


def _avro(writer, reader):
    if version("avro") != _AVRO:
        raise ValueError("expected avro " + _AVRO)
    from avro.compatibility import ReaderWriterCompatibilityChecker, SchemaCompatibilityType
    from avro.schema import parse

    with warnings.catch_warnings():
        warnings.simplefilter("error")
        result = ReaderWriterCompatibilityChecker().get_compatibility(
            parse(reader.decode("utf-8")), parse(writer.decode("utf-8"))
        )
    if result.compatibility == SchemaCompatibilityType.incompatible:
        return False
    if result.compatibility == SchemaCompatibilityType.compatible:
        return True
    raise ValueError("no comparison")


def _counterexample(writer, reader, sample):
    if version("jsonschema") != _JSON:
        raise ValueError("expected jsonschema " + _JSON)
    from jsonschema import Draft202012Validator as Validator

    for schema in (writer, reader):
        if schema.get("$schema", Validator.META_SCHEMA["$id"]) != Validator.META_SCHEMA["$id"]:
            raise ValueError("expected JSON Schema draft 2020-12")
        Validator.check_schema(schema)
    return Validator(writer).is_valid(sample) and not Validator(reader).is_valid(sample)


def _line(tool, writer, reader, accepts):
    return json.dumps({
        "tool": tool,
        "writer": hashlib.sha256(writer).hexdigest(),
        "reader": hashlib.sha256(reader).hexdigest(),
        "result": "compatible" if accepts else "incompatible",
    }, sort_keys=True) + "\n"


def avro(writer: bytes, reader: bytes) -> str:
    """Compare two Avro record schemas with Apache Avro."""
    for schema in (writer, reader):
        if _load(schema).get("type") != "record":
            raise ValueError("expected Avro records")
    try:
        accepts = _avro(writer, reader)
    except Exception:
        raise ValueError("Avro comparison unavailable") from None
    return _line("avro-" + _AVRO, writer, reader, accepts)


def rejected(writer: bytes, reader: bytes, example: bytes) -> str:
    """Report a synthetic message the writer permits but the reader rejects."""
    old, new = [_load(schema, local=True) for schema in (writer, reader)]
    sample = _load(example, schema=False, local=True)
    try:
        rejected_example = _counterexample(old, new, sample)
    except Exception:
        raise ValueError("JSON comparison unavailable") from None
    if not rejected_example:
        raise ValueError("example does not demonstrate a break")
    return _line("jsonschema-" + _JSON, writer, reader, False)

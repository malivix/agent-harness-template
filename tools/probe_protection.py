"""Read GitHub.com settings for one expected default branch. Never authorize a merge."""

import argparse
import json
import os
import re
import subprocess
import sys
from enum import Enum, IntEnum
from typing import NamedTuple
from urllib.parse import quote

if __package__:
    from .bounded_output import OutputTooLarge, read_output
    from .probe_merge import valid_sha
else:
    from bounded_output import OutputTooLarge, read_output
    from probe_merge import valid_sha

QUERY = """query($owner:String!, $repo:String!) {
  repository(owner:$owner, name:$repo) {
    id nameWithOwner defaultBranchRef {
      name target { oid }
      branchProtectionRule {
        requiresApprovingReviews requiresCodeOwnerReviews dismissesStaleReviews
        requiresStatusChecks requiredStatusCheckContexts requiresStrictStatusChecks
        isAdminEnforced
      }
    }
  }
}"""
MAX_BYTES = 2 * 1024 * 1024
READ_SECONDS = 10
GH = ("gh", "api", "--hostname", "github.com")


class Outcome(IntEnum):
    OBSERVED = 0
    GAP = 1
    INCOMPLETE = 2


class Setting(Enum):
    CHECK = "required check"
    OWNER = "code owner review"
    STALE = "dismiss stale reviews"
    STRICT = "strict checks"


class Target(NamedTuple):
    repository: str
    branch: str
    tip: str

    def queries(self):
        """Return read commands for this target or raise Incomplete before any request."""
        if (
            not re.fullmatch(
                r"[a-zA-Z0-9-]{1,39}/[a-zA-Z0-9_.-]{1,100}", self.repository
            )
            or self.repository.split("/")[1] in (".", "..")
            or not valid_sha(self.tip)
            or not re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9_./-]{0,254}", self.branch)
            or ".." in self.branch
            or any(
                not part or part.startswith(".") or part.endswith(".lock")
                for part in self.branch.split("/")
            )
            or self.branch.endswith(".")
        ):
            raise Incomplete(
                "input",
                "invalid target",
                "use OWNER/REPO, the default branch and a full lowercase commit ID",
            )
        owner, name = self.repository.split("/")
        classic = (
            *GH,
            "graphql",
            "-f",
            "query=" + QUERY,
            "-f",
            "owner=" + owner,
            "-f",
            "repo=" + name,
        )
        path = f"repos/{self.repository}/rules/branches/{quote(self.branch, safe='')}"
        return classic, (*GH, "--method", "GET", "--paginate", "--slurp", path)


class Incomplete(ValueError):
    """Report a stable error without exposing settings or names."""

    def __init__(self, code, cause, remedy):
        super().__init__(f"{cause} (protection-{code})\nhelp: {remedy}")


def require_field(condition):
    if not condition:
        raise Incomplete(
            "format",
            "incomplete GitHub settings",
            "inspect the response format and read access",
        )


def object_fields(pairs):
    record = dict(pairs)
    require_field(len(record) == len(pairs))
    return record


def flag(record, key):
    value = record[key]
    require_field(type(value) is bool)
    return value


def review_settings(record, owner_key, stale_key):
    found = set()
    if flag(record, owner_key):
        found.add(Setting.OWNER)
    if flag(record, stale_key):
        found.add(Setting.STALE)
    return found


def status_settings(contexts, strict):
    require_field(isinstance(contexts, list))
    require_field(all(isinstance(name, str) and name.strip() for name in contexts))
    found = set()
    if "required" in contexts:
        found.add(Setting.CHECK)
    if contexts and strict:
        found.add(Setting.STRICT)
    return found


def classic_settings(rule):
    if rule is None:
        return set()
    found = set()
    contexts = rule["requiredStatusCheckContexts"]
    checks = flag(rule, "requiresStatusChecks")
    status = status_settings(
        [] if contexts is None and not checks else contexts,
        flag(rule, "requiresStrictStatusChecks"),
    )
    if checks:
        found.update(status)
    reviews = review_settings(rule, "requiresCodeOwnerReviews", "dismissesStaleReviews")
    if flag(rule, "requiresApprovingReviews"):
        found.update(reviews)
    flag(rule, "isAdminEnforced")
    return found


def active_settings(pages):
    require_field(isinstance(pages, list) and pages)
    found = set()
    for page in pages:
        require_field(isinstance(page, list))
        for rule in page:
            found.update(rule_settings(rule))
    return found


def rule_settings(rule):
    kind = rule["type"]
    require_field(isinstance(kind, str) and re.fullmatch(r"[a-z][a-z0-9_]*", kind))
    if kind == "pull_request":
        return review_settings(
            rule["parameters"],
            "require_code_owner_review",
            "dismiss_stale_reviews_on_push",
        )
    if kind == "required_status_checks":
        parameters = rule["parameters"]
        checks = parameters["required_status_checks"]
        require_field(isinstance(checks, list))
        return status_settings(
            [row["context"] for row in checks],
            flag(parameters, "strict_required_status_checks_policy"),
        )
    return set()


def verified_rule(data, target):
    require_field(isinstance(data, dict) and "errors" not in data)
    repository = data["data"]["repository"]
    reference = repository["defaultBranchRef"]
    require_field(isinstance(repository["id"], str) and repository["id"].strip())
    if (
        repository["nameWithOwner"] != target.repository
        or reference["name"] != target.branch
        or reference["target"]["oid"] != target.tip
    ):
        raise Incomplete(
            "target",
            "different repository, branch or commit",
            "confirm the default branch and its full commit ID",
        )
    return reference["branchProtectionRule"]


CLI_ENVIRONMENT = (
    "PATH",
    "HOME",
    "XDG_CONFIG_HOME",
    "GH_CONFIG_DIR",
    "GH_TOKEN",
    "GITHUB_TOKEN",
)


def read(query):
    """Run one read with only GitHub CLI settings and the search path."""
    environment = {key: os.environ[key] for key in CLI_ENVIRONMENT if key in os.environ}
    environment["GH_PROMPT_DISABLED"] = "1"
    try:
        return read_output(query, MAX_BYTES, READ_SECONDS, environment)
    except OutputTooLarge:
        raise Incomplete(
            "size", "response exceeds 2 MiB", "inspect the complete settings separately"
        ) from None
    except subprocess.TimeoutExpired:
        raise Incomplete(
            "time",
            "request to GitHub timed out",
            "check the connection and repeat the report",
        ) from None
    except (OSError, subprocess.CalledProcessError):
        raise Incomplete(
            "read",
            "cannot read GitHub settings",
            "check `gh`, repository access and the connection",
        ) from None


def reject_constant(_value):
    raise ValueError("Invalid JSON number")


def decode(raw):
    try:
        return json.loads(
            raw.decode("utf-8"),
            object_pairs_hook=object_fields,
            parse_constant=reject_constant,
        )
    except (ValueError, RecursionError):
        raise Incomplete(
            "json",
            "invalid GitHub response",
            "inspect the JSON format and repeat the report",
        ) from None


def observe(target):
    classic, active = target.queries()
    # Compare bytes so a second response cannot substitute 1 for true.
    # A change in serialization can also make the observation inconclusive.
    data = read(classic)
    rule = verified_rule(decode(data), target)
    classic_controls = classic_settings(rule)
    pages = read(active)
    active_controls = active_settings(decode(pages))
    if pages != read(active) or data != read(classic):
        raise Incomplete(
            "changed",
            "settings or target changed",
            "repeat the report with the current tip",
        )
    return rule, classic_controls, active_controls


RECOMMENDED = {Setting.CHECK, Setting.OWNER, Setting.STALE}


def outcome(rule, classic, active):
    if RECOMMENDED <= classic | active:
        return Outcome.OBSERVED
    return Outcome.INCOMPLETE if rule is None else Outcome.GAP


def report(rule, classic, active):
    """Show positive sources. Null classic data cannot establish absence."""
    print("Settings only. Verify enforcement separately.")
    for item in Setting:
        sources = []
        if item in classic:
            sources.append("classic")
        if item in active:
            sources.append("rulesets")
        absent = "missing" if item in RECOMMENDED else "off"
        print(
            item.value
            + ": "
            + (" + ".join(sources) or (absent if rule is not None else "unknown"))
        )
    admins = "unknown" if rule is None else str(rule["isAdminEnforced"]).lower()
    print("classic isAdminEnforced: " + admins)
    result = outcome(rule, classic, active)
    if result is Outcome.INCOMPLETE:
        raise Incomplete(
            "classic",
            "no classic rule returned",
            "confirm the missing settings with the owner",
        )
    if result is Outcome.GAP:
        print("help: compare the missing settings with the adoption guide")
    return result


class Arguments(argparse.ArgumentParser):
    def error(self, message):
        raise Incomplete(
            "usage",
            "invalid arguments",
            "supply `OWNER/REPO`, the default branch and its full commit ID",
        )


def main(argv=None):
    """Report the selected settings. Return 2 for an incomplete observation."""
    parser = Arguments(description=__doc__, allow_abbrev=False)
    parser.add_argument("repository", metavar="OWNER/REPO")
    parser.add_argument("branch", help="Expected default branch")
    parser.add_argument("tip", help="Full commit ID at the branch tip")
    try:
        arguments = parser.parse_args(argv)
        target = Target(arguments.repository, arguments.branch, arguments.tip)
        return report(*observe(target))
    except Incomplete as error:
        print(error, file=sys.stderr)
    except (KeyError, TypeError, RecursionError):
        print(
            "incomplete GitHub response (protection-fields)\nhelp: inspect the settings and read access",
            file=sys.stderr,
        )
    return Outcome.INCOMPLETE


if __name__ == "__main__":
    sys.exit(main())

"""Extract a local knowledge base from Copilot session checkpoints.

This tool reads local Copilot session metadata and checkpoint summaries. It
does not read raw transcript events by default, and it refuses to write output
inside the reflog repository.
"""

from __future__ import annotations

import argparse
import json
import re
import sqlite3
import sys
from dataclasses import dataclass, field
from datetime import datetime, timezone
from pathlib import Path
from typing import Iterable

import yaml


REPO_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_SOURCE = Path.home() / ".copilot" / "session-state"
DEFAULT_OUTPUT_ROOT = Path.home() / ".copilot" / "session-kb"
SECTION_RE = re.compile(r"<([a-z_]+)>\s*([\s\S]*?)\s*</\1>", re.IGNORECASE)
CHECKPOINT_RE = re.compile(r"^(\d+)-(.+)\.md$")
SECRET_KEY_RE = re.compile(
    r"(?i)\b(token|pat|password|secret|authorization|connection_string|connectionstring|api_key|apikey)\b"
)
HOME_PATH_RE = re.compile(re.escape(str(Path.home())), re.IGNORECASE)
HOME_PATH_ESCAPED_RE = re.compile(re.escape(str(Path.home()).replace("\\", "\\\\")), re.IGNORECASE)
HOME_PATH_FORWARD_RE = re.compile(re.escape(str(Path.home()).replace("\\", "/")), re.IGNORECASE)
SECRET_ENV_RE = re.compile(r"\$env:[A-Z0-9_]*(?:TOKEN|PAT|PASSWORD|SECRET|KEY)[A-Z0-9_]*", re.IGNORECASE)
EMAIL_RE = re.compile(r"\b[A-Z0-9._%+-]+@[A-Z0-9.-]+\.[A-Z]{2,}\b", re.IGNORECASE)
GUID_RE = re.compile(r"\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b", re.IGNORECASE)
AUTH_RE = re.compile(r"(?i)\b(Bearer|Basic)\s+[A-Za-z0-9._~+/=-]+")
QUERY_SECRET_RE = re.compile(r"(?i)([?&](?:sig|token|access_token|client_secret|code)=)[^&\s)]+")
WORK_ITEM_RE = re.compile(r"(?i)\b(?:work item|wi|bug|task|story)\s*#?\s*(\d{5,10})\b")
PR_RE = re.compile(r"(?i)\b(?:pr|pull request)\s*#?\s*(\d{5,10})\b|#(\d{5,10})\b")
BRANCH_RE = re.compile(r"\b(?:users|feature|bugfix|hotfix|release)/[A-Za-z0-9._/-]+\b")
PATH_RE = re.compile(r"(?:[A-Za-z]:\\|%USERPROFILE%\\|~/)[^\s`'\"<>]+|(?:[\w.-]+/)+(?:[\w.-]+\.[A-Za-z0-9]+)")

DEFAULT_KNOWN_REPOS = {"control-center": "reflog", "reflog": "reflog"}
DEFAULT_GENERIC_REPOS = ["Projects", "workspace1", "workspace2", "workspace3"]
DEFAULT_PERSONAL_REPOS = ["reflog"]


def load_kb_config() -> dict:
    """Load optional personal repo mappings from session_kb.config.yaml.

    The committed code ships generic defaults only. Copy
    session_kb.config.example.yaml to session_kb.config.yaml (gitignored) to
    add your own repo names, content hints, and privacy markers.
    """
    path = Path(__file__).with_name("session_kb.config.yaml")
    if not path.exists():
        return {}
    try:
        return yaml.safe_load(path.read_text(encoding="utf-8")) or {}
    except (OSError, yaml.YAMLError) as exc:
        print(f"warning: ignoring unreadable {path.name}: {exc}", file=sys.stderr)
        return {}


_KB_CONFIG = load_kb_config()

KNOWN_REPOS = {str(k).lower(): str(v) for k, v in DEFAULT_KNOWN_REPOS.items()}
KNOWN_REPOS.update({str(k).lower(): str(v) for k, v in (_KB_CONFIG.get("known_repos") or {}).items()})

GENERIC_REPOS = set(_KB_CONFIG.get("generic_repos") or DEFAULT_GENERIC_REPOS)

CONTENT_REPO_HINTS = tuple(
    (str(name), tuple(str(h).lower() for h in hints))
    for name, hints in (_KB_CONFIG.get("content_repo_hints") or [])
)

_PRIVACY = _KB_CONFIG.get("privacy") or {}
PERSONAL_REPOS = {str(r).lower() for r in (_PRIVACY.get("personal_repos") or DEFAULT_PERSONAL_REPOS)}
PERSONAL_MARKERS = tuple(str(m).lower() for m in (_PRIVACY.get("personal_markers") or []))
WORK_MARKERS = tuple(str(m).lower() for m in (_PRIVACY.get("work_markers") or []))

SECTION_ORDER = ("overview", "work_done", "technical_details", "important_files", "next_steps")


@dataclass
class RedactionStats:
    local_paths: int = 0
    emails: int = 0
    guids: int = 0
    auth_headers: int = 0
    query_secrets: int = 0
    secret_lines: int = 0

    def add(self, other: "RedactionStats") -> None:
        self.local_paths += other.local_paths
        self.emails += other.emails
        self.guids += other.guids
        self.auth_headers += other.auth_headers
        self.query_secrets += other.query_secrets
        self.secret_lines += other.secret_lines

    def to_dict(self) -> dict[str, int]:
        return {
            "local_paths": self.local_paths,
            "emails": self.emails,
            "guids": self.guids,
            "auth_headers": self.auth_headers,
            "query_secrets": self.query_secrets,
            "secret_lines": self.secret_lines,
        }


@dataclass
class Fact:
    section: str
    kind: str
    text: str
    entities: dict[str, list[str]] = field(default_factory=dict)


@dataclass
class Checkpoint:
    index: int
    title: str
    file_name: str
    sections: dict[str, str]
    facts: list[Fact]


@dataclass
class SessionRecord:
    session_id: str
    source_dir: Path
    title: str
    repo: str
    repo_slug: str
    privacy_tier: str
    cwd: str | None
    git_root: str | None
    repository: str | None
    branch: str | None
    host_type: str | None
    created_at: str | None
    updated_at: str | None
    checkpoints: list[Checkpoint]
    redactions: RedactionStats


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Extract a local KB from Copilot session checkpoints.")
    parser.add_argument("--source", type=Path, default=DEFAULT_SOURCE, help="Copilot session-state root.")
    parser.add_argument("--output", type=Path, help="Output folder. Defaults to ~/.copilot/session-kb/<timestamp>.")
    parser.add_argument("--include-history", action="store_true", help="Include checkpoint <history> sections.")
    parser.add_argument("--metadata-only", action="store_true", help="Skip checkpoint facts and write session indexes only.")
    return parser.parse_args()


def resolve_output(path: Path | None) -> Path:
    if path is None:
        stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
        path = DEFAULT_OUTPUT_ROOT / stamp
    output = path.expanduser().resolve()
    repo = REPO_ROOT.resolve()
    if output == repo or repo in output.parents:
        raise SystemExit(f"Refusing to write KB output inside the repo: {output}")
    return output


def safe_slug(value: str) -> str:
    slug = re.sub(r"[^A-Za-z0-9]+", "-", value.strip().lower()).strip("-")
    return slug or "unknown"


def read_workspace(session_dir: Path) -> dict:
    path = session_dir / "workspace.yaml"
    if not path.exists():
        return {}
    try:
        return yaml.safe_load(path.read_text(encoding="utf-8")) or {}
    except (OSError, yaml.YAMLError):
        return {}


def normalize_repo(workspace: dict) -> tuple[str, str, str]:
    repository = str(workspace.get("repository") or "").strip()
    cwd = str(workspace.get("cwd") or "").strip()
    git_root = str(workspace.get("git_root") or "").strip()
    host_type = str(workspace.get("host_type") or "").strip().lower()
    candidates = [repository, Path(git_root).name if git_root else "", Path(cwd).name if cwd else "", cwd, git_root]
    joined = " ".join(c.lower() for c in candidates if c)

    for needle, repo in KNOWN_REPOS.items():
        if needle in joined:
            return repo, safe_slug(repo), privacy_tier(repo, repository, host_type, cwd, git_root)

    if repository:
        repo = repository.rsplit("/", 1)[-1]
    elif git_root:
        repo = Path(git_root).name
    elif cwd:
        repo = Path(cwd).name
    else:
        repo = "unknown"

    return repo, safe_slug(repo), privacy_tier(repo, repository, host_type, cwd, git_root)


def privacy_tier(repo: str, repository: str, host_type: str, cwd: str, git_root: str) -> str:
    combined = " ".join([repo, repository, host_type, cwd, git_root]).lower()
    if repo.lower() in PERSONAL_REPOS or any(m in combined for m in PERSONAL_MARKERS):
        return "personal"
    if host_type == "ado" or any(m in combined for m in WORK_MARKERS):
        return "work-local"
    if repo == "unknown":
        return "unknown"
    return "local"


def redact_text(text: str) -> tuple[str, RedactionStats]:
    stats = RedactionStats()
    stats.local_paths += len(HOME_PATH_RE.findall(text))
    stats.local_paths += len(HOME_PATH_ESCAPED_RE.findall(text))
    stats.local_paths += len(HOME_PATH_FORWARD_RE.findall(text))
    value = redact_home_paths(text)

    stats.secret_lines += len(SECRET_ENV_RE.findall(value))
    value = SECRET_ENV_RE.sub("$env:[redacted]", value)

    stats.auth_headers += len(AUTH_RE.findall(value))
    value = AUTH_RE.sub(r"\1 [redacted]", value)

    stats.query_secrets += len(QUERY_SECRET_RE.findall(value))
    value = QUERY_SECRET_RE.sub(r"\1[redacted]", value)

    stats.emails += len(EMAIL_RE.findall(value))
    value = EMAIL_RE.sub("[email]", value)

    stats.guids += len(GUID_RE.findall(value))
    value = GUID_RE.sub("[guid]", value)

    redacted_lines: list[str] = []
    for line in value.splitlines():
        if SECRET_KEY_RE.search(line):
            stats.secret_lines += 1
            redacted_lines.append(redact_secret_line(line))
        else:
            redacted_lines.append(line)
    return "\n".join(redacted_lines), stats


def redact_optional(value: object, stats: RedactionStats) -> str | None:
    if value is None:
        return None
    redacted, extra = redact_text(str(value))
    stats.add(extra)
    return redacted


def redact_home_paths(value: str) -> str:
    value = HOME_PATH_ESCAPED_RE.sub(r"%USERPROFILE%", value)
    value = HOME_PATH_FORWARD_RE.sub("%USERPROFILE%", value)
    return HOME_PATH_RE.sub("%USERPROFILE%", value)


def display_path(path: Path) -> str:
    return redact_home_paths(str(path))


def redact_secret_line(line: str) -> str:
    if ":" in line:
        key, _ = line.split(":", 1)
        return f"{key}: [redacted]"
    if "=" in line:
        key, _ = line.split("=", 1)
        return f"{key}=[redacted]"
    return "[redacted secret-bearing line]"


def parse_sections(text: str) -> dict[str, str]:
    sections: dict[str, str] = {}
    for match in SECTION_RE.finditer(text):
        sections[match.group(1).lower()] = match.group(2).strip()
    return sections


def checkpoint_title(path: Path) -> tuple[int, str]:
    match = CHECKPOINT_RE.match(path.name)
    if not match:
        return 0, path.stem
    title = match.group(2).replace("-", " ").strip().title()
    return int(match.group(1)), title


def extract_facts(sections: dict[str, str], include_history: bool) -> list[Fact]:
    allowed = set(SECTION_ORDER)
    if include_history:
        allowed.add("history")

    facts: list[Fact] = []
    for section in SECTION_ORDER + (("history",) if include_history else ()):
        text = sections.get(section)
        if not text or section not in allowed:
            continue
        for kind, value in section_facts(section, text):
            cleaned = value.strip()
            if cleaned:
                facts.append(Fact(section=section, kind=kind, text=cleaned, entities=extract_entities(cleaned)))
    return facts


def section_facts(section: str, text: str) -> Iterable[tuple[str, str]]:
    if section == "overview":
        compact = " ".join(line.strip() for line in text.splitlines() if line.strip())
        if compact:
            yield "overview", compact[:2000]
        return

    for raw_line in text.splitlines():
        line = raw_line.strip()
        if not line:
            continue
        if re.match(r"^[-*]\s+", line):
            yield "bullet", re.sub(r"^[-*]\s+", "", line)
        elif re.match(r"^\d+\.\s+", line):
            yield "step", re.sub(r"^\d+\.\s+", "", line)
        elif line.startswith("|"):
            continue
        elif len(line) <= 500:
            yield "note", line


def extract_entities(text: str) -> dict[str, list[str]]:
    entities: dict[str, set[str]] = {
        "work_items": set(),
        "prs": set(),
        "branches": set(),
        "paths": set(),
    }
    entities["work_items"].update(match.group(1) for match in WORK_ITEM_RE.finditer(text))
    for match in PR_RE.finditer(text):
        value = match.group(1) or match.group(2)
        if value:
            entities["prs"].add(value)
    entities["branches"].update(BRANCH_RE.findall(text))
    entities["paths"].update(PATH_RE.findall(text))
    return {key: sorted(values) for key, values in entities.items() if values}


def load_session(session_dir: Path, include_history: bool, metadata_only: bool) -> SessionRecord:
    workspace = read_workspace(session_dir)
    repo, repo_slug, tier = normalize_repo(workspace)
    redactions = RedactionStats()
    title = redact_optional(workspace.get("name") or session_dir.name, redactions) or session_dir.name
    checkpoints: list[Checkpoint] = []

    if not metadata_only:
        checkpoint_dir = session_dir / "checkpoints"
        for path in sorted(checkpoint_dir.glob("[0-9][0-9][0-9]-*.md")):
            try:
                raw = path.read_text(encoding="utf-8")
            except OSError:
                continue
            sanitized, stats = redact_text(raw)
            redactions.add(stats)
            sections = parse_sections(sanitized)
            index, title_from_file = checkpoint_title(path)
            facts = extract_facts(sections, include_history)
            checkpoints.append(
                Checkpoint(
                    index=index,
                    title=title_from_file,
                    file_name=path.name,
                    sections=sections,
                    facts=facts,
                )
            )

    repo, repo_slug, tier = refine_repo_from_content(repo, workspace, title, checkpoints)

    return SessionRecord(
        session_id=str(workspace.get("id") or session_dir.name),
        source_dir=session_dir,
        title=title,
        repo=repo,
        repo_slug=repo_slug,
        privacy_tier=tier,
        cwd=redact_optional(workspace.get("cwd"), redactions),
        git_root=redact_optional(workspace.get("git_root"), redactions),
        repository=redact_optional(workspace.get("repository"), redactions),
        branch=redact_optional(workspace.get("branch"), redactions),
        host_type=redact_optional(workspace.get("host_type"), redactions),
        created_at=redact_optional(workspace.get("created_at"), redactions),
        updated_at=redact_optional(workspace.get("updated_at"), redactions),
        checkpoints=checkpoints,
        redactions=redactions,
    )


def refine_repo_from_content(
    repo: str,
    workspace: dict,
    title: str,
    checkpoints: list[Checkpoint],
) -> tuple[str, str, str]:
    if repo not in GENERIC_REPOS:
        return repo, safe_slug(repo), privacy_tier(
            repo,
            str(workspace.get("repository") or ""),
            str(workspace.get("host_type") or "").lower(),
            str(workspace.get("cwd") or ""),
            str(workspace.get("git_root") or ""),
        )

    haystack_parts = [title, str(workspace.get("repository") or ""), str(workspace.get("cwd") or ""), str(workspace.get("git_root") or "")]
    for checkpoint in checkpoints:
        haystack_parts.extend(fact.text for fact in checkpoint.facts)
    haystack = "\n".join(haystack_parts).lower()

    for candidate_repo, hints in CONTENT_REPO_HINTS:
        if any(hint in haystack for hint in hints):
            return candidate_repo, safe_slug(candidate_repo), privacy_tier(
                candidate_repo,
                str(workspace.get("repository") or ""),
                str(workspace.get("host_type") or "").lower(),
                str(workspace.get("cwd") or ""),
                str(workspace.get("git_root") or ""),
            )

    if repo in {"workspace1", "workspace2", "workspace3"}:
        fallback = f"{repo}-multi-root"
    else:
        fallback = "cross-repo"
    return fallback, safe_slug(fallback), privacy_tier(
        fallback,
        str(workspace.get("repository") or ""),
        str(workspace.get("host_type") or "").lower(),
        str(workspace.get("cwd") or ""),
        str(workspace.get("git_root") or ""),
    )


def collect_sessions(source: Path, include_history: bool, metadata_only: bool) -> list[SessionRecord]:
    sessions: list[SessionRecord] = []
    for session_dir in sorted(source.iterdir()):
        if not session_dir.is_dir():
            continue
        sessions.append(load_session(session_dir, include_history, metadata_only))
    return sessions


def init_db(path: Path) -> sqlite3.Connection:
    conn = sqlite3.connect(path)
    conn.executescript(
        """
        CREATE TABLE sessions (
            session_id TEXT PRIMARY KEY,
            repo TEXT NOT NULL,
            repo_slug TEXT NOT NULL,
            privacy_tier TEXT NOT NULL,
            title TEXT,
            cwd TEXT,
            git_root TEXT,
            repository TEXT,
            branch TEXT,
            host_type TEXT,
            created_at TEXT,
            updated_at TEXT,
            source_dir TEXT NOT NULL,
            checkpoint_count INTEGER NOT NULL,
            fact_count INTEGER NOT NULL
        );

        CREATE TABLE checkpoints (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            session_id TEXT NOT NULL,
            checkpoint_index INTEGER NOT NULL,
            title TEXT NOT NULL,
            file_name TEXT NOT NULL,
            section_count INTEGER NOT NULL,
            fact_count INTEGER NOT NULL
        );

        CREATE TABLE facts (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            session_id TEXT NOT NULL,
            repo TEXT NOT NULL,
            checkpoint_file TEXT NOT NULL,
            section TEXT NOT NULL,
            kind TEXT NOT NULL,
            text TEXT NOT NULL,
            entities_json TEXT NOT NULL DEFAULT '{}'
        );

        CREATE TABLE entities (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            session_id TEXT NOT NULL,
            repo TEXT NOT NULL,
            entity_type TEXT NOT NULL,
            value TEXT NOT NULL,
            source TEXT NOT NULL
        );

        CREATE INDEX idx_sessions_repo ON sessions(repo);
        CREATE INDEX idx_facts_repo ON facts(repo);
        CREATE INDEX idx_facts_section ON facts(section);
        CREATE INDEX idx_entities_type_value ON entities(entity_type, value);
        """
    )
    return conn


def write_db(output: Path, sessions: list[SessionRecord]) -> None:
    conn = init_db(output / "kb.sqlite")
    try:
        for session in sessions:
            fact_count = sum(len(checkpoint.facts) for checkpoint in session.checkpoints)
            conn.execute(
                """
                INSERT INTO sessions (
                    session_id, repo, repo_slug, privacy_tier, title, cwd, git_root, repository,
                    branch, host_type, created_at, updated_at, source_dir, checkpoint_count, fact_count
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                """,
                (
                    session.session_id,
                    session.repo,
                    session.repo_slug,
                    session.privacy_tier,
                    session.title,
                    session.cwd,
                    session.git_root,
                    session.repository,
                    session.branch,
                    session.host_type,
                    session.created_at,
                    session.updated_at,
                    display_path(session.source_dir),
                    len(session.checkpoints),
                    fact_count,
                ),
            )
            for checkpoint in session.checkpoints:
                conn.execute(
                    """
                    INSERT INTO checkpoints (
                        session_id, checkpoint_index, title, file_name, section_count, fact_count
                    ) VALUES (?, ?, ?, ?, ?, ?)
                    """,
                    (
                        session.session_id,
                        checkpoint.index,
                        checkpoint.title,
                        checkpoint.file_name,
                        len(checkpoint.sections),
                        len(checkpoint.facts),
                    ),
                )
                for fact in checkpoint.facts:
                    conn.execute(
                        """
                        INSERT INTO facts (
                            session_id, repo, checkpoint_file, section, kind, text, entities_json
                        ) VALUES (?, ?, ?, ?, ?, ?, ?)
                        """,
                        (
                            session.session_id,
                            session.repo,
                            checkpoint.file_name,
                            fact.section,
                            fact.kind,
                            fact.text,
                            json.dumps(fact.entities, sort_keys=True),
                        ),
                    )
                    for entity_type, values in fact.entities.items():
                        for value in values:
                            conn.execute(
                                """
                                INSERT INTO entities (session_id, repo, entity_type, value, source)
                                VALUES (?, ?, ?, ?, ?)
                                """,
                                (session.session_id, session.repo, entity_type, value, checkpoint.file_name),
                            )
        conn.commit()
    finally:
        conn.close()


def write_markdown(output: Path, sessions: list[SessionRecord], include_history: bool) -> None:
    repos: dict[str, list[SessionRecord]] = {}
    for session in sessions:
        repos.setdefault(session.repo, []).append(session)

    write_index(output, repos, include_history)
    for repo, repo_sessions in sorted(repos.items(), key=lambda item: item[0].lower()):
        repo_slug = repo_sessions[0].repo_slug
        repo_dir = output / "repos" / repo_slug
        sessions_dir = repo_dir / "sessions"
        sessions_dir.mkdir(parents=True, exist_ok=True)
        write_repo_index(repo_dir, repo, repo_sessions)
        for session in repo_sessions:
            if not session.checkpoints:
                continue
            write_session_file(sessions_dir, session)
    write_redaction_report(output, sessions)


def write_index(output: Path, repos: dict[str, list[SessionRecord]], include_history: bool) -> None:
    lines = [
        "# Session KB",
        "",
        f"Generated: {datetime.now(timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ')}",
        "",
        "This local KB is built from Copilot checkpoint summaries and workspace metadata. Raw transcript events are excluded.",
        "",
        f"History sections included: {'yes' if include_history else 'no'}",
        "",
        "| Repo | Sessions | Checkpoints | Facts | Privacy tier |",
        "|---|---:|---:|---:|---|",
    ]
    for repo, sessions in sorted(repos.items(), key=lambda item: item[0].lower()):
        checkpoints = sum(len(session.checkpoints) for session in sessions)
        facts = sum(len(checkpoint.facts) for session in sessions for checkpoint in session.checkpoints)
        tiers = ", ".join(sorted({session.privacy_tier for session in sessions}))
        slug = sessions[0].repo_slug
        lines.append(f"| [{repo}](repos/{slug}/index.md) | {len(sessions)} | {checkpoints} | {facts} | {tiers} |")
    (output / "index.md").write_text("\n".join(lines) + "\n", encoding="utf-8")


def write_repo_index(repo_dir: Path, repo: str, sessions: list[SessionRecord]) -> None:
    lines = [
        f"# {repo}",
        "",
        "| Session | Branch | Created | Checkpoints | Facts |",
        "|---|---|---|---:|---:|",
    ]
    for session in sorted(sessions, key=lambda item: item.created_at or item.updated_at or "", reverse=True):
        facts = sum(len(checkpoint.facts) for checkpoint in session.checkpoints)
        link = session_file_name(session) if session.checkpoints else ""
        title = sanitize_table(session.title)
        session_cell = f"[{title}](sessions/{link})" if link else title
        lines.append(
            f"| {session_cell} | {sanitize_table(session.branch or '')} | {session.created_at or ''} | {len(session.checkpoints)} | {facts} |"
        )
    (repo_dir / "index.md").write_text("\n".join(lines) + "\n", encoding="utf-8")


def write_session_file(sessions_dir: Path, session: SessionRecord) -> None:
    lines = [
        f"# {session.title}",
        "",
        f"- Repo: {session.repo}",
        f"- Privacy tier: {session.privacy_tier}",
        f"- Branch: {session.branch or ''}",
        f"- Created: {session.created_at or ''}",
        f"- Updated: {session.updated_at or ''}",
        f"- Session: {session.session_id[:8]}",
        "",
    ]
    for checkpoint in session.checkpoints:
        lines.extend([f"## {checkpoint.index:03d}. {checkpoint.title}", ""])
        for section in SECTION_ORDER:
            section_facts = [fact for fact in checkpoint.facts if fact.section == section]
            if not section_facts:
                continue
            lines.extend([f"### {section.replace('_', ' ').title()}", ""])
            for fact in section_facts:
                lines.append(f"- {fact.text}")
            lines.append("")
    (sessions_dir / session_file_name(session)).write_text("\n".join(lines), encoding="utf-8")


def session_file_name(session: SessionRecord) -> str:
    date = (session.created_at or session.updated_at or "undated")[:10]
    return f"{date}-{safe_slug(session.title)[:64]}-{session.session_id[:8]}.md"


def sanitize_table(value: str) -> str:
    return value.replace("|", "\\|").replace("\n", " ")


def write_redaction_report(output: Path, sessions: list[SessionRecord]) -> None:
    total = RedactionStats()
    for session in sessions:
        total.add(session.redactions)
    lines = [
        "# Redaction report",
        "",
        "| Rule | Count |",
        "|---|---:|",
    ]
    for key, value in total.to_dict().items():
        lines.append(f"| {key.replace('_', ' ')} | {value} |")
    lines.extend(
        [
            "",
            "The extractor skipped raw transcript events and VS Code metadata. The generated KB is local work data and should stay out of git.",
            "",
        ]
    )
    (output / "redaction-report.md").write_text("\n".join(lines), encoding="utf-8")


def validate_output(output: Path) -> None:
    offenders: list[str] = []
    for path in output.rglob("*"):
        if not path.is_file() or path.suffix.lower() not in {".md", ".txt"}:
            continue
        text = path.read_text(encoding="utf-8", errors="ignore")
        if str(Path.home()) in text:
            offenders.append(f"{path}: local home path")
        if EMAIL_RE.search(text):
            offenders.append(f"{path}: email")
        if AUTH_RE.search(text):
            offenders.append(f"{path}: auth header")
        for line in text.splitlines():
            if SECRET_KEY_RE.search(line) and (":" in line or "=" in line) and "[redacted]" not in line:
                offenders.append(f"{path}: secret-bearing line")
                break
    if offenders:
        raise SystemExit("Validation failed:\n" + "\n".join(offenders[:50]))


def main() -> None:
    args = parse_args()
    source = args.source.expanduser().resolve()
    if not source.exists():
        raise SystemExit(f"Session source not found: {source}")
    output = resolve_output(args.output)
    output.mkdir(parents=True, exist_ok=True)

    sessions = collect_sessions(source, include_history=args.include_history, metadata_only=args.metadata_only)
    write_db(output, sessions)
    write_markdown(output, sessions, include_history=args.include_history)
    validate_output(output)

    checkpoints = sum(len(session.checkpoints) for session in sessions)
    facts = sum(len(checkpoint.facts) for session in sessions for checkpoint in session.checkpoints)
    print(json.dumps({
        "output": str(output),
        "sessions": len(sessions),
        "checkpoints": checkpoints,
        "facts": facts,
        "database": str(output / "kb.sqlite"),
    }, indent=2))


if __name__ == "__main__":
    main()

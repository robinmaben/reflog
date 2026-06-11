---
goal: Product Requirements Document for a Local Agent Workspace
version: 1.0
date_created: 2026-04-01
last_updated: 2026-04-01
owner: reflog contributors
tags: [research, prd, product, terminal, agents]
---

# Introduction

This document defines a research-derived product plan for a local agent workspace product. The product solves the operational overhead of running AI coding agents, dev servers, workers, and shell sessions across many terminal tabs by consolidating them into one status-driven desktop workspace. The expected impact is lower cognitive load, fewer silent local failures, faster onboarding, and better agent performance because agents can inspect the real local stack state.

The key words "MUST", "MUST NOT", "REQUIRED", "SHALL", "SHALL NOT", "SHOULD", "SHOULD NOT", "RECOMMENDED", "MAY", and "OPTIONAL" in this document are to be interpreted as described in RFC 2119.

**Cross-reference conventions**: This document uses standardized prefixes for traceability — `FR-` (functional requirements), `NFR-` (non-functional requirements), `FM-` (failure modes), `AC-` (acceptance criteria), and `RD-` (resolved decisions). When a `.req.md` exists, identifiers from that document are referenced directly.

## 1. Goals and Non-Goals

The product plan aims to define a focused local-workspace product rather than a broad IDE or cloud agent platform. It emphasizes deterministic process visibility, lightweight supervision, and safe collaboration through version-controlled configuration.

- **Goal 1**: The product MUST consolidate local agents, application services, and shell sessions into one project workspace with clear health and status visibility.
- **Goal 2**: The product MUST reduce silent local failures through crash detection, rate-limited auto-restart, and attention-oriented notifications.
- **Goal 3**: The product MUST let external AI agents operate with current local context through an MCP bridge that exposes logs, process state, and control actions.
- **Goal 4**: The product MUST make team onboarding reproducible through a shared manifest while preserving user-specific local processes.
- **Non-Goal 1**: The initial release MUST NOT include a built-in code editor or attempt to replace the user's preferred IDE.
- **Non-Goal 2**: The initial release MUST NOT provide hosted model execution, cloud agents, or vendor-owned AI APIs.
- **Non-Goal 3**: The product MUST NOT replace Docker, CI/CD, deployment tooling, or remote container orchestration.
- **Non-Goal 4**: The initial release MUST NOT depend on live multi-user session sharing or remote handoff features.

### In Scope

- A desktop workspace that groups project commands, agent commands, and ad-hoc terminal sessions.
- Process lifecycle supervision with start, stop, restart, crash detection, auto-restart, file-watch restart, and orphan recovery.
- Status-driven UI primitives including visible state, notifications, search, grouping, and keyboard-first actions.
- A plain-text shared manifest with local overrides and trust review for changed commands.
- An MCP bridge that exposes process state, recent logs, and restart actions to external AI agents.

### Out of Scope (deferred)

- Built-in source code editing or editor plugin ecosystems — deferred to keep the product focused on local process orchestration.
- Native remote collaboration, session streaming, or screen-sharing workflows — deferred because the first-order problem is local workspace clarity.
- Cloud-based multi-agent orchestration — deferred because the core thesis is local-first supervision.
- Container lifecycle management and deployment orchestration — deferred because they broaden the product beyond its intended scope.

## 2. Terminology

| Term | Definition |
| ------ | ---------- |
| Project Workspace | A named unit of local development that aggregates processes, agents, terminals, and configuration for one repository or application. |
| Process Supervisor | The runtime component that launches, monitors, restarts, and stops managed commands. |
| Agent Process | A managed command whose executable is a CLI-based AI assistant or coding agent. |
| Shared Manifest | A version-controlled plain-text file that declares the shared commands for a project. |
| Local Override | A user-only configuration entry that extends or modifies a workspace without changing the shared manifest. |
| Trust Review | A safety gate that requires approval before newly introduced or changed shared commands may run. |
| MCP Bridge | A local Model Context Protocol server that exposes workspace state and limited control actions to AI agents. |
| Orphan Recovery | A recovery flow that handles managed processes that survive an unexpected app exit. |

## 3. Solution Architecture

The product SHALL be a local-first native desktop application with five primary layers: workspace model, manifest/config layer, process supervisor, terminal runtime, and MCP bridge. The workspace model defines the user-visible entities. The manifest/config layer persists shared and local commands. The process supervisor owns execution state and restart policy. The terminal runtime owns PTY-backed interaction and output capture. The MCP bridge exposes read and limited write operations to external AI agents.

The architecture SHOULD keep platform-specific PTY, shell, and notification integrations behind adapters so the domain layer remains portable across operating systems. The product MUST preserve a strict trust boundary between configuration ingestion and command execution.

```mermaid
flowchart LR
    User[Developer] --> App[Desktop Workspace App]
    Editor[Existing Editor or IDE] -. remains separate .-> App
    App --> Workspace[Workspace Model]
    Workspace --> Manifest[Shared Manifest + Local Overrides]
    Workspace --> Supervisor[Process Supervisor]
    Supervisor --> PTY[PTY and Shell Runtime]
    Supervisor --> Watchers[Crash Detection and File Watchers]
    Supervisor --> Notify[Native Notifications]
    PTY --> Logs[Log Buffer and Safe Summaries]
    App --> MCP[MCP Bridge]
    MCP --> Agents[External CLI Agents]
    Agents --> Logs
    Agents --> Supervisor
```

## 4. Requirements

**Summary**: The product plan is constrained by a local-first thesis, tool neutrality, safe execution of shared commands, and a requirement that agentic workflows remain visible and controllable without forcing users into a new editor or model provider.

**Items**:

- **REQ-001**: The product MUST provide one project workspace that launches and supervises local services, agent processes, and shell sessions from a unified status surface. Traces: FR-001, FR-002, FR-003, FR-004.
- **REQ-002**: The product MUST expose current workspace state to external AI agents through an MCP bridge that supports process discovery, recent-log inspection, and controlled restart actions. Traces: FR-005.
- **REQ-003**: The product MUST use a plain-text shared manifest plus local-only overrides so teams can reproduce shared commands while individuals retain private workflows. Traces: FR-006, FR-008.
- **SEC-001**: The product MUST require Trust Review before executing newly introduced or materially changed shared commands and MUST show command, working directory, and environment overrides during review. Traces: FR-007, NFR-004, FM-002.
- **CON-001**: The initial release MUST remain a dedicated workspace product and MUST NOT include a built-in editor, built-in model hosting, or cloud execution dependencies.
- **GUD-001**: Agents SHOULD be treated as generic managed commands so the product stays neutral across CLI tools and providers. Traces: FR-003, NFR-008.
- **PAT-001**: The implementation SHOULD use a manifest-driven domain model, PTY-backed terminals, and a supervisor-centric architecture so process truth has one authoritative source. Traces: FR-002, FR-004, NFR-007.
- **OPS-001**: The product SHOULD optimize for glanceable status, native notifications, and keyboard-first operation to reduce local workflow interruption. Traces: FR-009, FR-010, NFR-006.

## 5. Risk Classification

**Risk**: 🟡 MEDIUM

**Summary**: The product surface is intentionally narrow, which reduces strategic risk, but the technical core is sensitive to PTY fidelity, shell bootstrap behavior, cross-platform process supervision, and trust-safe configuration execution. Medium risk is appropriate because the workflow is clear while the runtime correctness burden is high.

**Items**:

- **RISK-001**: Shell behavior differs significantly across shells and operating systems, which can break command parity with the user's normal terminal.
- **RISK-002**: Incorrect process-state detection can undermine the product's primary value by showing false health or stale failure states.
- **RISK-003**: Restart logic can create user-hostile crash loops unless thresholds and visibility rules are implemented correctly.
- **RISK-004**: MCP client behavior varies, so tool contracts must remain conservative and deterministic.
- **ASSUMPTION-001**: Users already have their preferred CLI agents installed and authenticated outside the product.
- **ASSUMPTION-002**: Teams are willing to commit a shared manifest to version control as a source of truth.
- **ASSUMPTION-003**: The market opportunity favors a focused workspace product that complements editors rather than replacing them.

## 6. Dependencies

**Summary**: The product depends on reliable local runtime primitives, safe configuration parsing, and minimal but robust integration layers rather than large external platform dependencies.

**Items**:

- **DEP-001**: A PTY and process-management layer that supports PID tracking, stdin or stdout piping, and lifecycle callbacks on supported desktop platforms.
- **DEP-002**: A YAML or equivalent manifest parser plus schema validation layer for shared and local configuration.
- **DEP-003**: File watching for manifest sync and restart-on-change workflows.
- **DEP-004**: A local MCP server implementation with deterministic tool schemas and explicit permission boundaries.
- **DEP-005**: Native notification APIs for crash and attention events.
- **DEP-006**: A persistence layer for project metadata, trust history, and local-only overrides.
- **DEP-007**: Optional privacy-preserving analytics and crash reporting infrastructure that excludes project-sensitive data.

## 7. Quality & Testing

**Summary**: Quality assurance MUST focus on runtime correctness, terminal fidelity, safety of changed command execution, and the usability of keyboard-first workflows. Failures in these areas directly damage the core value proposition.

**Items**:

- **TEST-001**: Workspace lifecycle integration tests for start-all, stop-all, restart, and mixed success or failure scenarios.
- **TEST-002**: Crash loop and rate-limiting tests that validate error-state transitions and recovery controls.
- **TEST-003**: PTY fidelity tests for ANSI rendering, paste, modified keys, login-shell behavior, and interactive prompts.
- **TEST-004**: Manifest sync and Trust Review tests covering changed commands, bulk trust, and local-vs-shared transitions.
- **TEST-005**: MCP contract tests for process enumeration, log retrieval, restart actions, and deterministic not-found errors.
- **TEST-006**: Orphan Recovery tests validating reattach and terminate flows after simulated app crashes.
- **TEST-007**: Keyboard navigation, command palette, search, grouping, and accessibility regression tests.
- **TEST-008**: Privacy and analytics tests that verify code, project names, and terminal content are not exfiltrated.

### Acceptance Criteria

| ID | Criterion | Verification | Traces To |
| ---- | --------- | ------------ | --------- |
| AC-001 | A user can launch or stop a full Project Workspace from one control surface and inspect the state of each managed item without changing applications. | Manual and integration test | REQ-001, FR-001, FR-002 |
| AC-002 | Services, workers, and AI agents appear in the same workspace list and use the same lifecycle controls. | Manual and integration test | REQ-001, GUD-001, FR-003 |
| AC-003 | A running managed command accepts direct terminal input and renders ANSI output without visual corruption in supported shells. | PTY compatibility test | REQ-001, PAT-001, FR-004 |
| AC-004 | An MCP client can list processes, read recent logs, and restart an eligible process through deterministic tool calls. | Contract and integration test | REQ-002, FR-005 |
| AC-005 | Shared configuration remains plain text, and another developer can reproduce the same shared command set from a cloned repository. | Manual team workflow test | REQ-003, FR-006, FR-008 |
| AC-006 | The product blocks changed shared commands until Trust Review is completed and shows the exact executable details during review. | Security and integration test | SEC-001, FR-007, FM-002 |
| AC-007 | The packaged app remains lightweight enough to launch quickly and feel meaningfully smaller than a full IDE. | Performance benchmark | CON-001, NFR-002 |
| AC-008 | A user can identify failed or restarting processes quickly and execute common actions entirely by keyboard. | Usability test | OPS-001, FR-009, FR-010, NFR-006 |
| AC-009 | The supervisor prevents infinite restart loops and surfaces explicit failure states after the retry threshold is exceeded. | Automated chaos test | REQ-001, FR-002, FM-001 |
| AC-010 | Project-sensitive data such as process names, code, and terminal contents are not emitted in analytics payloads or run without trust approval. | Security review and payload inspection | SEC-001, NFR-004, NFR-005 |

## 8. Security Considerations

- **Data handling**: Managed process output, logs, manifests, and local overrides SHOULD remain on the local machine by default. If summaries or analytics are generated, they MUST exclude source code, process names, project identifiers, and hidden terminal input unless the user explicitly opts into a secure alternative.
- **Input validation**: Shared manifests, local overrides, environment overrides, and MCP arguments MUST be schema-validated before use. Invalid or ambiguous configuration MUST fail closed rather than degrade into best-effort command execution.
- **Access control**: The product SHOULD operate within the permissions of the current local OS user and MUST NOT elevate privileges automatically. MCP control actions SHOULD be limited to the current user's local workspace context.
- **Secrets**: The product MUST NOT broker or store third-party model API keys beyond what the user's existing shell environment already provides. Secrets entered through hidden terminal input MUST NOT appear in summaries, analytics, or trust-review artifacts.

## 9. Deployment & Rollback

The product SHOULD be rolled out as a desktop beta to a narrow audience first, with feature flags for MCP actions, session summaries, and aggressive auto-restart behavior. Deployment MUST include crash reporting, opt-in diagnostics, and explicit upgrade notes when the shared manifest or trust model changes.

Rollback MUST support the following paths: disable MCP write actions while leaving read-only process visibility active, disable auto-restart while retaining manual restart, and fall back to read-only manifest sync warnings if Trust Review introduces blocking defects. If a release causes orphaned-process or shell-bootstrap regressions, the previous stable desktop build SHOULD remain available for manual downgrade.

## 10. Resolved Decisions

| ID | Decision | Rationale |
| ---- | ---------- | --------- |
| RD-001 | The product will remain a dedicated local workspace and will not embed a code editor in the initial release. | This preserves focus and avoids competing directly with mature IDEs. |
| RD-002 | AI agents will be represented as generic managed commands rather than as a proprietary built-in agent subsystem. | Tool neutrality is central to the product's value proposition and reduces vendor lock-in. |
| RD-003 | Shared configuration will use a plain-text manifest with a separate local-only override layer. | Teams need reproducible startup flows while individuals need private commands. |
| RD-004 | Workspace state will be exposed to external AI agents through an MCP bridge. | The main product insight is that agents perform better when they can inspect the live local stack. |
| RD-005 | The architecture will centralize process truth in a supervisor layer with PTY-backed terminals and platform adapters. | A single authority for runtime state reduces UI drift and improves portability. |

## 11. Alternatives Considered

| Alternative | Pros | Cons | Decision |
| ----------- | ---- | ---- | -------- |
| Full AI-native IDE | Deep editing integration and broader feature surface | High complexity, direct competition with established editors, weaker focus on local process supervision | Rejected — the product thesis is complementary local orchestration, not editor replacement |
| Terminal multiplexer only | Familiar to advanced terminal users and operationally lightweight | Poor discoverability, weak safety controls, no native process health or agent visibility model | Rejected — it does not solve the core cognitive-load problem for the target audience |
| Built-in proprietary AI agent | Strong vendor differentiation and tightly controlled UX | Forces model lock-in, increases support burden, weakens compatibility with existing CLI tools | Rejected — neutrality is strategically stronger for this product category |
| Cloud agent orchestration | Enables remote execution and larger workflows | Requires far more infrastructure and changes the product from local-first to platform-first | Rejected — deferred because it expands scope beyond the validated local problem |
| Electron-based desktop app | Large ecosystem and easier web-team staffing | Larger footprint and weaker alignment with the lightweight native positioning | Rejected — selected a native-first approach to preserve responsiveness and smaller install size |

## 12. Files

- **FILE-001**: `./local-agent-workspace.req.md` — normative requirements baseline for the derived product.
- **FILE-002**: `./local-agent-workspace.prd.md` — product plan, architecture, risks, and implementation phases.
- **FILE-003**: `./proposed/src/core/workspace-model.ts` — proposed domain model for workspaces, items, and status state.
- **FILE-004**: `./proposed/src/core/process-supervisor.ts` — proposed supervisor implementation for lifecycle and restart policy.
- **FILE-005**: `./proposed/src/core/mcp-bridge.ts` — proposed MCP tool layer for process and log access.
- **FILE-006**: `./proposed/src/config/manifest-schema.ts` — proposed manifest parser and validation schema.
- **FILE-007**: `./proposed/src/ui/trust-review.tsx` — proposed review UI for changed shared commands.

## 13. Implementation Plan

- EPIC-001: Establish the workspace model, manifest schema, and persistence layer for shared and local process definitions.

| Task | Description | Status | Relevant Files |
| ---- | ----------- | ------ | -------------- |
| ITEM-001 | Define the Workspace, WorkspaceItem, ProcessState, and TrustState domain models. | Not Started | ./proposed/src/core/workspace-model.ts |
| ITEM-002 | Define the shared-manifest and local-override schemas, including validation and migration rules. | Not Started | ./proposed/src/config/manifest-schema.ts |
| ITEM-003 | Implement project discovery, workspace loading, and persistence of local-only metadata. | Not Started | ./proposed/src/core/workspace-repository.ts, ./proposed/src/config/manifest-schema.ts |

- EPIC-002: Implement robust process supervision and PTY-backed terminal runtime behavior.

| Task | Description | Status | Relevant Files |
| ---- | ----------- | ------ | -------------- |
| ITEM-004 | Build the supervisor for start, stop, restart, state tracking, and crash-loop detection. | Not Started | ./proposed/src/core/process-supervisor.ts |
| ITEM-005 | Implement PTY-backed terminal sessions with login-shell bootstrap and interactive input. | Not Started | ./proposed/src/runtime/pty-adapter.ts, ./proposed/src/runtime/shell-bootstrap.ts |
| ITEM-006 | Add file-watch restart, rate limiting, and orphan recovery flows. | Not Started | ./proposed/src/core/process-supervisor.ts, ./proposed/src/runtime/orphan-recovery.ts |

- EPIC-003: Add agent interoperability and MCP-based stack visibility.

| Task | Description | Status | Relevant Files |
| ---- | ----------- | ------ | -------------- |
| ITEM-007 | Implement generic managed-agent definitions that reuse the same process lifecycle as services and utilities. | Not Started | ./proposed/src/core/workspace-model.ts, ./proposed/src/core/process-supervisor.ts |
| ITEM-008 | Implement MCP tools for process listing, log retrieval, and safe restart actions. | Not Started | ./proposed/src/core/mcp-bridge.ts |
| ITEM-009 | Add log buffering and safe summary generation that excludes hidden input. | Not Started | ./proposed/src/runtime/log-buffer.ts, ./proposed/src/runtime/session-summary.ts |

- EPIC-004: Implement trust-safe team workflows for shared configuration.

| Task | Description | Status | Relevant Files |
| ---- | ----------- | ------ | -------------- |
| ITEM-010 | Implement Trust Review for newly introduced or changed shared commands. | Not Started | ./proposed/src/ui/trust-review.tsx, ./proposed/src/config/trust-store.ts |
| ITEM-011 | Implement local-to-shared and shared-to-local process conversion flows. | Not Started | ./proposed/src/ui/workspace-sidebar.tsx, ./proposed/src/core/workspace-repository.ts |
| ITEM-012 | Add sync warnings, manifest change detection, and approval persistence across trusted updates. | Not Started | ./proposed/src/config/trust-store.ts, ./proposed/src/runtime/file-watch.ts |

- EPIC-005: Deliver keyboard-first UX, notifications, and daily-use polish.

| Task | Description | Status | Relevant Files |
| ---- | ----------- | ------ | -------------- |
| ITEM-013 | Implement command palette, search, grouping, reordering, and primary keyboard shortcuts. | Not Started | ./proposed/src/ui/command-palette.tsx, ./proposed/src/ui/workspace-sidebar.tsx |
| ITEM-014 | Implement visible status indicators, native notifications, and attention-state handling. | Not Started | ./proposed/src/ui/status-badges.tsx, ./proposed/src/runtime/notifications.ts |
| ITEM-015 | Add onboarding and demo-workspace flows that explain the shared-manifest model quickly. | Not Started | ./proposed/src/ui/onboarding.tsx |

- EPIC-006: Harden for beta release and future portability.

| Task | Description | Status | Relevant Files |
| ---- | ----------- | ------ | -------------- |
| ITEM-016 | Build automated test suites for lifecycle, PTY fidelity, trust review, MCP contracts, and privacy boundaries. | Not Started | ./proposed/tests/lifecycle.spec.ts, ./proposed/tests/mcp.spec.ts, ./proposed/tests/trust-review.spec.ts |
| ITEM-017 | Add privacy-preserving analytics, crash reporting, and release-quality performance checks. | Not Started | ./proposed/src/runtime/telemetry.ts, ./proposed/tests/performance.spec.ts |
| ITEM-018 | Validate platform adapter boundaries so Windows and Linux ports can reuse the shared domain layer. | Not Started | ./proposed/src/runtime/platform-adapter.ts, ./proposed/src/core/workspace-model.ts |

## 14. Change Log

No entries recorded. This section SHALL remain empty until an explicit update instruction requires change tracking.

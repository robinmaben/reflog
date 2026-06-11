---
goal: Derived Requirements for a Local Agent Workspace Product
version: 1.0
date_created: 2026-04-01
last_updated: 2026-04-01
owner: reflog contributors
tags: [research, requirements, product, terminal, agents]
---

# Introduction

Requirements Document for the following initiative: Research the public Solo product and express its essence as a self-contained requirements specification for a comparable local agent workspace product.

The key words "MUST", "MUST NOT", "REQUIRED", "SHALL", "SHALL NOT", "SHOULD", "SHOULD NOT", "RECOMMENDED", "MAY", and "OPTIONAL" in this document are to be interpreted as described in RFC 2119.

**Cross-reference conventions**: Functional requirements use the `FR-` prefix, non-functional requirements use `NFR-`, failure modes use `FM-`, and acceptance criteria use `AC-`. These prefixes enable traceability across sections and into the PRD.

## 1. Terminology

| Term | Definition |
| ------ | ---------- |
| Project Workspace | A named local environment that groups agents, services, shell sessions, logs, and configuration for one repository or application. |
| Managed Process | A long-running or on-demand command that the product starts, monitors, stops, restarts, and reports on. |
| Agent Process | A managed process whose executable is an AI-oriented CLI tool such as a coding agent or assistant. |
| Interactive Terminal | A PTY-backed terminal surface that accepts user input and renders ANSI output for a managed process or ad-hoc shell session. |
| Shared Manifest | A plain-text project configuration file committed to version control so teammates can run the same shared commands. |
| Local Process | A user-specific process definition that exists only on the local machine and is not committed to the shared manifest. |
| MCP Bridge | A Model Context Protocol server layer that exposes process status, logs, and control actions to external AI agents. |
| Trust Review | A mandatory approval step that presents a changed or newly introduced shared command before the product is allowed to execute it. |
| File-Watch Restart | A restart policy that reruns a managed process when relevant files change. |
| Orphan Recovery | A recovery flow that detects previously launched processes after an app crash or forced exit and lets the user reattach or terminate them. |

## 2. Scope

### In Scope

- A dedicated desktop workspace for local agents, long-running services, and shell sessions.
- Process lifecycle management including start, stop, restart, crash detection, auto-restart, and file-watch restart.
- A visual status surface that shows process health, logs, attention state, and keyboard-accessible actions.
- MCP exposure of process state, recent logs, and restart actions to external CLI agents.
- Plain-text shared configuration with local-only overrides and promotion or demotion between shared and local scope.
- Safety controls that require trust review for changed or newly introduced shared commands.

### Out of Scope (deferred)

- A built-in code editor or IDE replacement layer — the product is intentionally a workspace around the user's existing editor.
- Hosted or cloud-run AI agents — the initial scope is local-machine execution only.
- Replacement of Docker, container orchestration, CI/CD, or deployment pipelines — the product supervises local commands only.
- Live multi-user session sharing or remote handoff workflows — collaboration is limited to shared configuration in the initial scope.
- Proprietary model hosting, API key brokering, or agent marketplace features — the product uses the user's existing CLI tools and credentials.

## 3. Functional Requirements

- **FR-001**: Project Workspace Dashboard
  - **Description**: The product MUST let the user create, open, or discover a Project Workspace that presents all managed processes, agent processes, and interactive terminals in one status-oriented control surface.
  - **Acceptance Criteria**:
    - The Project Workspace SHALL display each managed item with a stable name, a current lifecycle state, and a visible primary action.
    - The user SHALL be able to start or stop the full Project Workspace from one control surface.
  - **Priority**: High
  - **Dependencies**: None

- **FR-002**: Managed Process Lifecycle
  - **Description**: The product MUST allow the user to define and run managed commands with start, stop, restart, crash detection, auto-restart after unexpected exit, optional file-watch restart, and restart rate limiting.
  - **Acceptance Criteria**:
    - An unexpected process exit SHALL transition the process to an error or restarting state without requiring manual refresh.
    - Auto-restart SHALL stop after a defined crash threshold and SHALL surface a visible failure state instead of looping indefinitely.
  - **Priority**: High
  - **Dependencies**: FR-001

- **FR-003**: Agent-as-Process Execution
  - **Description**: The product MUST treat any CLI-based AI agent as a managed process, using the same process model, controls, and visibility rules as other commands.
  - **Acceptance Criteria**:
    - A user SHALL be able to add a CLI agent command to a Project Workspace without product-specific wrappers.
    - An Agent Process SHALL appear in the same workspace list as application services and utilities.
  - **Priority**: High
  - **Dependencies**: FR-001, FR-002

- **FR-004**: Interactive Terminal Access
  - **Description**: The product MUST provide PTY-backed Interactive Terminals for managed processes and standalone shell sessions, and MUST support direct input to running commands.
  - **Acceptance Criteria**:
    - The user SHALL be able to type into a running managed command from inside the product.
    - Terminal rendering SHALL support ANSI colors, cursor movement, and paste operations that are common in local development workflows.
  - **Priority**: High
  - **Dependencies**: FR-002

- **FR-005**: MCP Bridge for AI Visibility
  - **Description**: The product MUST expose process status, recent logs, and restart actions through an MCP Bridge so external AI agents can inspect and manage the current local stack.
  - **Acceptance Criteria**:
    - An MCP client SHALL be able to enumerate managed processes and their lifecycle states.
    - An MCP client SHALL be able to fetch recent logs and request a restart for an eligible process.
  - **Priority**: High
  - **Dependencies**: FR-002, FR-003, FR-004

- **FR-006**: Shared and Local Configuration
  - **Description**: The product MUST store shared workspace configuration in a plain-text manifest and MUST support user-specific Local Processes that do not modify the shared manifest.
  - **Acceptance Criteria**:
    - A shared manifest SHALL be readable and writable as plain text.
    - A user SHALL be able to convert a Local Process to shared scope and convert a shared process to local scope through explicit action.
  - **Priority**: High
  - **Dependencies**: FR-001

- **FR-007**: Trust and Safety Review
  - **Description**: The product MUST require Trust Review before executing a newly introduced or materially changed shared command, and MUST present the exact command, working directory, and environment overrides before approval.
  - **Acceptance Criteria**:
    - Untrusted shared commands SHALL NOT expose executable start or restart actions before review is completed.
    - The user SHALL be able to approve one command or approve all commands that belong to the same trusted change set.
  - **Priority**: High
  - **Dependencies**: FR-006

- **FR-008**: Team Onboarding and Consistency
  - **Description**: The product MUST let teams reproduce the same shared local stack by committing the shared manifest to version control and opening the repository on another machine.
  - **Acceptance Criteria**:
    - A Project Workspace created from a repository with a shared manifest SHALL load the same shared command set for another user.
    - The product SHALL preserve the distinction between shared commands and Local Processes during sync.
  - **Priority**: Medium
  - **Dependencies**: FR-006, FR-007

- **FR-009**: Navigation and Organization
  - **Description**: The product SHOULD support keyboard-first navigation, a command palette, search, grouping, and reorderable workspace items so users can manage large local stacks efficiently.
  - **Acceptance Criteria**:
    - The user SHALL be able to trigger common workspace actions entirely by keyboard.
    - The user SHALL be able to group or reorder items without editing raw manifest text for every change.
  - **Priority**: Medium
  - **Dependencies**: FR-001

- **FR-010**: Notifications and Safe Summaries
  - **Description**: The product SHOULD provide native or in-app alerts when a process needs attention and MAY generate safe session summaries that exclude hidden input and sensitive prompts.
  - **Acceptance Criteria**:
    - A crash or attention-worthy state SHALL surface both visually in the workspace and through an operating-system-level or in-app notification channel.
    - Generated summaries SHALL exclude hidden terminal input such as passwords.
  - **Priority**: Medium
  - **Dependencies**: FR-002, FR-004

## 4. Non-Functional Requirements

- **NFR-001**: Reliability
  - **Metric:** At least 99% of observed process state transitions MUST be reflected in the UI within 2 seconds, and eligible auto-restarts MUST begin within 5 seconds unless restart rate limiting is active.
  - **Rationale:** The product's core promise is that users and agents can trust the displayed state of the local stack.
  - **Testing Approach:** Integration tests with synthetic crashes, state-transition telemetry assertions, and long-running soak tests.

- **NFR-002**: Footprint and Launch Performance
  - **Metric:** The desktop installer SHOULD remain at or below 50 MB, and a cold launch to an interactable workspace SHOULD complete within 3 seconds on supported baseline hardware.
  - **Rationale:** The product is positioned as a lightweight workspace rather than a heavyweight IDE.
  - **Testing Approach:** Build artifact size checks and startup benchmarks on baseline machines.

- **NFR-003**: Terminal Fidelity
  - **Metric:** Interactive Terminals MUST support ANSI rendering, cursor movement, paste, and commonly modified keys, and MUST launch with login and interactive shell state enabled on supported shells.
  - **Rationale:** Developers will reject the product if terminal behavior diverges from their normal shell environment.
  - **Testing Approach:** Automated PTY compatibility tests plus manual validation across supported shells.

- **NFR-004**: Security and Trust
  - **Metric:** The product MUST NOT execute newly introduced or materially changed shared commands before Trust Review, and analytics events MUST NOT contain project names, process names, source code, or terminal content.
  - **Rationale:** The product controls executable commands and therefore requires a strict trust boundary.
  - **Testing Approach:** Trust-gate integration tests, analytics payload inspection, and security review of manifest parsing.

- **NFR-005**: Privacy and Local-First Operation
  - **Metric:** Managed processes, logs, manifests, and agent credentials MUST remain local by default, and the product SHOULD continue operating offline except for optional periodic license checks when licensing is enabled.
  - **Rationale:** The value proposition depends on local control and low trust overhead.
  - **Testing Approach:** Offline usage tests, network inspection during local workflows, and credential boundary review.

- **NFR-006**: Usability
  - **Metric:** A user SHOULD be able to identify any stopped, crashed, or restarting process within 5 seconds from the main workspace, and the top 10 daily actions SHOULD be executable without a pointing device.
  - **Rationale:** The product exists to reduce cognitive load and tab juggling.
  - **Testing Approach:** Task-based usability sessions and command coverage analysis for keyboard flows.

- **NFR-007**: Portability of Core Logic
  - **Metric:** The architecture MUST isolate OS-specific PTY and notification adapters from shared workspace, manifest, and supervision logic so future Windows and Linux ports do not require a full rewrite of the domain layer.
  - **Rationale:** The public product direction includes multi-platform expansion.
  - **Testing Approach:** Module-boundary tests and platform abstraction reviews.

- **NFR-008**: Agent and Command Compatibility
  - **Metric:** Any executable command that launches successfully in the user's configured shell MUST be runnable as a managed item without requiring vendor-specific integration code.
  - **Rationale:** The product differentiates through tool neutrality and low lock-in.
  - **Testing Approach:** Compatibility matrix tests using representative agent CLIs and common dev servers.

## 5. Failure Modes and Recovery

| ID | Failure | Detection | Recovery |
| ---- | ------- | --------- | -------- |
| FM-001 | A managed process exits repeatedly and enters a crash loop. | The supervisor detects repeated non-zero exits inside a configurable time window. | The product stops automatic restart after the threshold, marks the process as failed, and requires explicit user action to resume. |
| FM-002 | A shared manifest changes after a branch switch, pull, or sync event. | The product detects a manifest content change by file watcher or sync hash mismatch. | The product blocks execution of affected commands, opens Trust Review, and requires explicit approval before running the changed commands. |
| FM-003 | An MCP client requests logs or restart for a process that no longer exists. | The MCP Bridge cannot resolve the requested process identifier to a live or known managed item. | The MCP Bridge returns a deterministic not-found or not-eligible error and keeps the remaining MCP session healthy. |
| FM-004 | The desktop app crashes or is force-closed while managed processes are still running. | The next app launch detects tracked PIDs that were previously associated with the Project Workspace. | The product presents an Orphan Recovery dialog that lets the user reattach or terminate the detected processes. |
| FM-005 | A command fails to start because the shell environment differs from the user's normal terminal. | Startup exits immediately or shell bootstrap diagnostics indicate missing aliases, functions, or runtime managers. | The product surfaces the exact startup error, retries with the configured login and interactive shell settings, and preserves the failure details for debugging. |
| FM-006 | Terminal summaries capture hidden or sensitive input. | The terminal session enters hidden-input mode or receives prompt metadata that indicates masked entry. | The summarization pipeline excludes masked input from summaries and any derived status artifacts. |
| FM-007 | UI status or notifications lag behind actual process state. | Heartbeat or process poll data conflicts with the last rendered state beyond the allowed threshold. | The product marks the process state as unknown, triggers a forced resync, and reconciles the UI with supervisor truth. |

## 6. Acceptance Criteria

| ID | Criterion | Verification | Traces To |
| ---- | --------- | ------------ | --------- |
| AC-001 | A Project Workspace shows every managed item with name, state, and one-click or one-keystroke primary actions. | Manual and integration test | FR-001 |
| AC-002 | Starting a workspace launches all eligible auto-start items from a single control surface, and stopping a workspace terminates them cleanly. | Integration test | FR-001, FR-002 |
| AC-003 | An unexpected process exit is visible within 2 seconds and either auto-restarts or enters a failed state after the configured retry threshold. | Automated integration test | FR-002, NFR-001, FM-001 |
| AC-004 | A CLI agent command can be added and launched as a managed item without vendor-specific integration code. | Manual and compatibility test | FR-003, NFR-008 |
| AC-005 | A running managed process accepts terminal input and renders ANSI output correctly in the Interactive Terminal. | Manual and PTY test | FR-004, NFR-003 |
| AC-006 | An MCP client can list processes, fetch recent logs, and request restart for an eligible process. | Contract and integration test | FR-005, FM-003 |
| AC-007 | A shared manifest remains plain text, and a user can move a process between shared and local scope through explicit actions. | Manual and persistence test | FR-006 |
| AC-008 | A changed shared command cannot be started until Trust Review is completed, and the review screen displays exact command, working directory, and environment overrides. | Integration and security test | FR-007, NFR-004, FM-002 |
| AC-009 | Another developer opening the same repository sees the same shared commands while Local Processes remain private to each machine. | Manual team workflow test | FR-008 |
| AC-010 | Search, grouping, reordering, command palette actions, and start or stop shortcuts are available without relying on mouse-only interactions. | Manual usability test | FR-009, NFR-006 |
| AC-011 | A crash or attention event produces a visible error state and a user-facing notification. | Integration and manual test | FR-010 |
| AC-012 | Hidden terminal input is excluded from generated summaries and summary-derived UI artifacts. | Security-focused manual test | FR-010, FM-006 |
| AC-013 | The application can restart after a crash and offer reattach or kill actions for orphaned managed processes. | Automated recovery test | FM-004, NFR-001 |
| AC-014 | Cold launch reaches an interactable workspace within 3 seconds on baseline hardware, and the packaged desktop installer remains at or below the defined size target. | Performance benchmark | NFR-002 |

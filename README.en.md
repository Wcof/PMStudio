# PM Studio

A local professional workbench for product managers, for discussion, direct delivery and continuing iteration with an existing agent host. PM Studio 3.0 opens on a workbench home with notifications, human todos, Agent tasks, metrics, project overview and plugins; existing project, task, document and prototype features remain. The core keeps only the workbench shell, home and protocols, while messages, todos and tasks are plugins; the workbench can also run as a plugin inside hosts such as DeepSeek Harness. The Rust core stores knowledge, decisions, tasks, artifacts and validation evidence. The host performs model reasoning, research and tool execution.

[Installation](INSTALL.md) · [3.0 workbench design](docs/pm-studio-v3-design.md) · [Workbench and plugin protocol](.agents/skills/pm-studio/references/workbench.md) · [Methods](methods/README.md) · [Design](docs/pm-studio-v2-design.md) · [Project status](ROADMAP.md) · [中文](README.md)

Build with `cargo build --locked` and run `./target/debug/pm-studio studio`. The project list groups local sessions from Codex, Claude Code, DeepSeek Harness, ZCode, WorkBuddy and AtomCode by canonical directory. It extracts directory and time metadata without retaining or displaying conversation text. Each project must have a matching PM Studio receipt, binary digest, Skill and configuration. Add an installed directory manually when a host index is unavailable. Use `--no-open` to print the local address.

The default home is the workbench: notifications, human todos, Agent tasks, metrics, projects and plugin management. Human todos are completed by people and use `workbench_todo_create` / `workbench_todo_update`; Agent tasks are executed and accepted by the host and are read-only in the workbench. Use the **Projects** navigation entry for the original project list.

Plugins use `plugin.json` with declarative JSON data, a stdio JSON-RPC process (`snapshot` / `action` / `tool`), or protocol 2 standard MCP / slot views. Protocol 2 adds lazy MCP (stdio or loopback HTTP), skill progressive disclosure via `workbench_plugin_skill_read`, `contributes` views (home-card / project-tab / sidebar-panel) and sandboxed iframes without `allow-same-origin` (pm-studio-plugin-v2 postMessage whitelist). The shared tool count is now 50: new `workbench_requests` is the unified dispatch bus (claim/lease/run_id/canvas bridge), and `doc_read` / `doc_edit` / `doc_compile_contract` provide single-source Markdown PRD reading, atomic editing and M4 rule_contract projection. Two new built-in plugins, `pm-discovery` and `pm-verify`, add a confidence board and acceptance/retro flywheel. Examples live in `examples/workbench-plugins/` (`weekly-brief`, `mcp-reference`). DeepSeek Harness adapters live in `adapters/dsh-workbench/` (Host + Client panel) and `adapters/dsh-workbench-mcp/` (config-only MCP bundle).

- Search by project, path or host. Filter by active, needs attention or completed. Recent activity controls ordering. Current task and delivery evidence determines status.
- Double-click a project card, press Enter on a focused card, or tap on a touchscreen. Return home to switch projects. Start work in the original host.
- The Tasks tab groups AI execution stages, acceptance evidence, research, decisions and logs. The Documents tab shows PRDs and other project documents. Use Command K or Ctrl K to search within a project.
- The Prototypes tab opens an overview of all boards, grouped by prototype directory. Drag boards to arrange them, double-click to edit a page, then return to the previous view. In single-page editing, a floating Layers sidebar on the left lists the page's element hierarchy; click a layer to select it, hover to preview its position, and copy a selected element with the Copy element action or Ctrl/Command+D. Use the Rectangle or Text tool to draw an element directly on the canvas, then edit its text, position, size or style. Saving a page changes its source. Generate a temporary cover only for a trusted prototype.
- After the first successful visit in a supported browser, offline fallback at the same address caches only static HTML and CSS.

The task contract independently selects discussion or delivery, demo or continuing project, and model-first or search-first research. Every route retrieves internal knowledge first. Sources distinguish user statements, project documents, external observations, model inference and implementation evidence.

Install the portable [pm-studio skill](.agents/skills/pm-studio/SKILL.md) from GitHub in your product directory.

The skill installer requires Node.js 22.20 or later. Building the PM Studio runtime requires Git and Rust 1.89 or later. The agent checks these requirements using the included installation guide.

```sh
npx skills add Wcof/PMStudio --skill pm-studio
```

This command installs Skill files only. On first use, ask your agent to initialize the product and configure its host; the Skill requires running the bundled installer. You can also run it directly:

```sh
node .agents/skills/pm-studio/scripts/setup.mjs --root "$PWD" --hosts all
```

Use `all` for Codex, Claude Code, WorkBuddy/CodeBuddy, ZCode, and DeepSeek Harness, or a comma-separated host selection such as `codex,claude-code`. Setup installs the project runtime, preserves existing servers and hooks, initializes a new project, and verifies real MCP calls. Follow the receipt for host trust and reload steps; DeepSeek Harness requires loading the generated overlay. Add `--check` to diagnose configuration and runtime availability. A successful direct MCP probe does not establish that an agent session has loaded the configuration.

The skill includes setup instructions, host guidance and the shared task workflow. WorkBuddy desktop uses project `.workbuddy` paths and a user-level MCP registry; it is separate from CodeBuddy CLI. Import the generated JSON or explicitly supply `--workbuddy-config /user/.workbuddy`. DeepSeek Harness requires loading the overlay or adding the server in its MCP manager; the default overlay does not require a separately installed Hook bridge. Setup never grants host trust.

Version 2.3.2 adds local runtime observations. Run `pm-studio --root /absolute/product diagnostics` to distinguish setup probes, MCP/CLI calls, native Hooks, explicit checks and delivery gates. Logs retain three files of up to 2 MiB each, omit prompt/argument bodies and credentials, and are never uploaded. Hook inspection isolates missing historical artifacts; Buddy stop output now requests a blocking decision. A recorded block request does not establish that the host resumed. See [runtime observations](docs/pm-studio-runtime-observation.md).

Version 2.5.0 rechecks delivery files, evidence, research, and acceptance coverage on `task_resume`. Check both `invalidated_inputs` and `completion_issues` before reusing a completed task. Preserve history by starting follow-up work with `parent_id`. Revisions retain explicit context and its dependencies after the context checkpoint. Use `delivery_status`, `unverified_artifacts` and `rule_consumers` to check outstanding work and shared rules. Both layout and visual evidence require decodable PNGs at the registered dimensions. The [room booking example](examples/room-booking/README.md) includes a PRD and an interactive demo. Run `PM_STUDIO_PLAYWRIGHT=/absolute/path/to/playwright PM_STUDIO_BROWSER=chrome node evals/room-booking.mjs` to check the sample. Read `failures` for mismatched assertions and evidence paths. Use `node evals/check-method-search.mjs` after building the debug CLI to compare the first five suggestions against historical labels. These results measure discovery only.

Version 2.3.4 groups observations by project, task and execution. Use the internal MCP tool `runtime_diagnostics` or `diagnostics --task <task_id> --run <run_id>`. Tool `_trace` metadata links calls without shared active-task state. Timelines include stage snapshots, method reads, individual checks and Hook associations. Existing stage results carry the agent's account of external tools, explicitly marked as declarations. Missing links, retention limits and host enforcement remain visible; the protocol imposes no tool order or design style.

Start naturally with a product request such as “帮我做一个需求”. For explicit invocation, use `/pm-studio` or the installed `/PM Studio` command in Claude Code, CodeBuddy, and WorkBuddy. Codex uses `/skills` to select PM Studio or `$pm-studio`. A literal `/PM Studio` is a text alias only in hosts that forward it to the model. Reload the target project, review host permissions, and verify actual tool calls; the installation receipt and START.md distinguish written configuration from a working session. See INSTALL for acceptance steps and ROADMAP for publication and verification status.

Build with Rust 1.89 or later.

```sh
cargo build --locked --release
./target/release/pm-studio --root /absolute/path/to/project serve
```

The CLI and stdio MCP server share the same typed API. Use `pm-studio tools` to inspect schemas and `pm-studio call TOOL --input @request.json` to invoke an operation. Project data uses Markdown with YAML frontmatter and versioned JSON. All 52 methods and 113 references, including design baselines and license notices, are embedded in the binary and loaded on demand.

Use `--hosts atomcode` to install the shared Skill and project MCP configuration for AtomCode; task completion uses an explicit CLI check. Prototypes use [PM Studio's built-in canvas](.agents/skills/pm-studio/references/canvas.md).

Run `./target/release/pm-studio canvas examples/room-booking` from the repository after building. In an installed project, use `.pm-studio/runtime/bin/pm-studio canvas pm/artifacts/prototype` with your own local prototype path. Add `--no-open` to print local URLs without opening a browser or `--feedback` to read review notes. Node.js serves the workspace and static HTML on separate loopback ports. Single pages open in edit mode. Drag to move, drag one of the 8 handles to resize, or double-click plain text. Use the Rectangle or Text tool to draw a new element on the canvas, then continue editing it in place. The inspector previews position, size, and style; changes auto-save after a short pause. Use undo and redo as before. Switch to interaction mode to operate the prototype. Annotate dynamic content without a unique source location. The New board button in the layers header creates a blank HTML board (name, width and height) and opens it for hand drawing in single-page edit mode. The Trial view next to Demo opens the current board as its original HTML page in a full-window view for direct use: real clicks, inputs and link navigation, without slide order; Restart and Exit are at the bottom. Export a ZIP for an interactive presentation with source files. PNG, PDF, and image-based PPTX exports require Playwright and Chromium.

During MCP drawing, `design_generation` reports begin, update, end or cancel for one run. The open canvas refreshes changed boards and highlights reported targets with an outline and subtle particles. User interaction dismisses the current batch. Independent runs clear separately and expire after 60 seconds without updates. Ordinary file changes refresh content without drawing effects. See the [canvas protocol](.agents/skills/pm-studio/references/canvas.md).

The design workspace (M7) provides a read-only `design_snapshot` tool for CLI and MCP. Run `pm-studio call design_snapshot --input '{"directory":"pm/artifacts/prototype"}'` to inspect boards, links, files and pending feedback. Each HTML prototype gets a dedicated subdirectory. Keep evidence and private files outside it. Under `artifacts/`, `.cache/` and `node_modules/` directories are excluded from project revision and size checks. Workspace writes into them are rejected. Delivery (M4) rechecks supported assets recursively. Files directly under the shared `artifacts/` root retain the previous explicit registration rules. Install the matching 2.5.x runtime and Skill together.

Canvas prototypes include individual screen designs and an editable overview by default. Keep the individual designs, collect all delivered screens and key states on one overview canvas, and refresh the overview after later changes. Explicit user preferences take precedence. See the [canvas delivery rules](.agents/skills/pm-studio/references/workflow.md#canvas-delivery).

Version 2.3.3 connects design research, asset reuse and visual evidence. For new designs and visual revisions, the bundled [design reuse guide](.agents/skills/pm-studio/references/design-reuse.md) connects actual product research, task-based design-system selection, real components and tokens, and screenshot review. Agents choose the direction and inspect representative screens before expanding the full scope. Visual evidence must bind PNG attachments, planned page states and viewports, design references and concrete observations; unresolved blockers prevent a pass. Review the canvas and runnable implementation separately. Geometry checks do not establish visual quality.

`import_discover` inventories V1 configuration and artifacts before import. The importer preserves original content, maps template fields, and retains reviewed decisions during repeated imports. Artifact registration accepts `supporting_files` and a `prototype_pages` map, binding declared source files, assets and rendered HTML snapshots to the validation digest.

```sh
cargo fmt --check
cargo check --locked
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Version 2.1 requires structured research: actual observations and design decisions for new products, reusable references with applicability, or a documented user/offline or bounded-change basis. Model-first changes order, not the need for research. The host supplies search and browser tools.

Version 2.2 bundles offline design baselines for Web, H5, WeChat mini programs, iOS, and Android, plus visual review guidance and third-party notices. The bootstrap Skill also includes a compact baseline. When research tools or the network are unavailable, `bundled` research binds the actual local reference text, version, and digest; current competitor claims remain unverified. Explicit live-research requirements and actual UI checks are not waived. See [design research](docs/pm-studio-design-research.md).

Prototype size follows roles, requirements, complete journeys, and information architecture. Add pages as needed; a previous prototype's page count does not constrain a redesign. Version 2.2.1 removes page, journey, and step count caps from each plan. File and evidence capacity protections still apply: split delivery into batches when needed while preserving the full scope and acceptance criteria. Representative pages establish the direction before the remaining agreed pages are completed.

The default target is desktop Web at 1920×1080 CSS pixels. Additional desktop sizes, H5, mini programs and apps require an explicit requirement; layout checks cover only registered viewports and their source references.

Version 2.3.1 requires business_rules with decisions, actors, conditions, effects and positive/negative cases. Unresolved key decisions cannot pass. Verification cases contain executable steps and assertions; the bundled browser runner observes identity across pages, permission effects, downloads, request examples and layout screenshots. The core recomputes results from separate observation logs, binding both artifact bytes and the verification contract. Changed expectations require new observations. Old manifests remain readable but require manifest 3 / execution report 2 registration and actual re-verification. Documents and their prototypes must share a `rule_contract` file with identical rule definitions. Boolean-only business evidence, missing execution steps and unbound document quotations are rejected. The browser runner supports isolated clock advancement for expiry and recovery tests. Business completeness and visual judgement still require real review. See [verification protocol](.agents/skills/pm-studio/references/verification.md).

Tests exercise public task workflows, recovery, revisions, source provenance, artifact freshness, migration, personal knowledge export and actual stdio transport. Current host compatibility, model evaluation and remaining acceptance work are recorded in ROADMAP.

Development and verification reuse the repository's single `target/` directory and incremental cache, rebuilding only when source changes; do not create multiple targets or repeatedly copy new binaries. Update an installed project's `.pm-studio/runtime/bin/pm-studio` in place rather than keeping extra build copies.

The `skills/` tree preserves V1 source materials. The public bootstrap lives in `.agents/skills/pm-studio/`, and the runtime uses the `methods/` catalog. See the Chinese README for every migration mapping. PM Studio is licensed under MIT with historical attribution preserved in LICENSE. The bundled Repository Quality Guard engineering skill retains its own [Apache-2.0 license](.agents/skills/repository-quality-guard/LICENSE).

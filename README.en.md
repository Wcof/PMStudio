# PM Studio

A local product workspace for discussion, direct delivery and continuing iteration with an existing agent host. The Rust core stores knowledge, decisions, tasks, artifacts and validation evidence. The host performs model reasoning, research and tool execution.

[Installation](INSTALL.md) · [Methods](methods/README.md) · [Design](docs/pm-studio-v2-design.md) · [Project status](ROADMAP.md) · [中文](README.md)

The task contract independently selects discussion or delivery, demo or continuing project, and model-first or search-first research. Every route retrieves internal knowledge first. Sources distinguish user statements, project documents, external observations, model inference and implementation evidence.

Install the portable [pm-studio skill](.agents/skills/pm-studio/SKILL.md) from GitHub in your product directory.

The skill installer requires Node.js 22.20 or later. Building the PM Studio runtime requires Git and Rust 1.89 or later. The agent checks these requirements using the included installation guide.

```sh
npx skills add Wcof/PMStudio --skill pm-studio
```

The skill includes setup instructions, host guidance and the shared task workflow. Select a host with `--agent codex`, `--agent claude-code`, `--agent codebuddy`, or another supported target. WorkBuddy reads the project `.codebuddy/skills/` directory. Agents using DeepSeek follow their host's skill and tool support. The agent can use either the CLI or a configured stdio MCP server. See INSTALL for repository distribution commands and ROADMAP for publication and host verification status.

Build with Rust 1.89 or later.

```sh
cargo build --locked --release
./target/release/pm-studio --root /absolute/path/to/project serve
```

The CLI and stdio MCP server share the same typed API. Use `pm-studio tools` to inspect schemas and `pm-studio call TOOL --input @request.json` to invoke an operation. Project data uses Markdown with YAML frontmatter and versioned JSON. All 52 methods and 103 reference documents are embedded in the binary and loaded on demand.

`import_discover` inventories V1 configuration and artifacts before import. The importer preserves original content, maps template fields, and retains reviewed decisions during repeated imports. Artifact registration accepts `supporting_files` and a `prototype_pages` map, binding declared source files, assets and rendered HTML snapshots to the validation digest.

```sh
cargo fmt --check
cargo check --locked
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Tests exercise public task workflows, recovery, revisions, source provenance, artifact freshness, migration, personal knowledge export and actual stdio transport. Current host compatibility, model evaluation and remaining acceptance work are recorded in ROADMAP.

The `skills/` tree preserves V1 source materials. The public bootstrap lives in `.agents/skills/pm-studio/`, and the runtime uses the `methods/` catalog. See the Chinese README for every migration mapping. PM Studio is licensed under MIT with historical attribution preserved in LICENSE. The bundled Repository Quality Guard engineering skill retains its own [Apache-2.0 license](.agents/skills/repository-quality-guard/LICENSE).

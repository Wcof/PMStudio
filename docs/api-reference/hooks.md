# API Catalog: hooks

由源码自动生成。检索结果只负责候选召回，是否复用必须继续阅读真实源码。

## `hooks/post_generation.py`

### `hooks.post_generation.Finding`

- Kind: `class`
- Visibility: `public`
- Source: `hooks/post_generation.py:33`
- Signature: `class Finding`

### `hooks.post_generation.PageStats`

- Kind: `class`
- Visibility: `public`
- Source: `hooks/post_generation.py:40`
- Signature: `class PageStats`

### `hooks.post_generation.PrototypeParser`

- Kind: `class`
- Visibility: `public`
- Source: `hooks/post_generation.py:47`
- Signature: `class PrototypeParser(HTMLParser)`

### `hooks.post_generation.PrototypeParser.__init__`

- Kind: `method`
- Visibility: `public`
- Source: `hooks/post_generation.py:48`
- Signature: `PrototypeParser.__init__(self) -> None`

### `hooks.post_generation.PrototypeParser.handle_starttag`

- Kind: `method`
- Visibility: `public`
- Source: `hooks/post_generation.py:53`
- Signature: `PrototypeParser.handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None`

### `hooks.post_generation.PrototypeParser.handle_startendtag`

- Kind: `method`
- Visibility: `public`
- Source: `hooks/post_generation.py:76`
- Signature: `PrototypeParser.handle_startendtag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None`

### `hooks.post_generation.PrototypeParser.handle_endtag`

- Kind: `method`
- Visibility: `public`
- Source: `hooks/post_generation.py:79`
- Signature: `PrototypeParser.handle_endtag(self, tag: str) -> None`

### `hooks.post_generation.PrototypeParser.handle_data`

- Kind: `method`
- Visibility: `public`
- Source: `hooks/post_generation.py:83`
- Signature: `PrototypeParser.handle_data(self, data: str) -> None`

### `hooks.post_generation.load_json`

- Kind: `function`
- Visibility: `public`
- Source: `hooks/post_generation.py:89`
- Signature: `load_json(path: Path, findings: list[Finding]) -> dict[str, Any] | None`

### `hooks.post_generation.validate_artifact_schemas`

- Kind: `function`
- Visibility: `public`
- Source: `hooks/post_generation.py:108`
- Signature: `validate_artifact_schemas(paths: dict[str, Path], data: dict[str, dict[str, Any] | None], findings: list[Finding]) -> None`

### `hooks.post_generation.validate_shared`

- Kind: `function`
- Visibility: `public`
- Source: `hooks/post_generation.py:161`
- Signature: `validate_shared(root: Path) -> list[Finding]`

### `hooks.post_generation.validate_content_plan`

- Kind: `function`
- Visibility: `public`
- Source: `hooks/post_generation.py:168`
- Signature: `validate_content_plan(path: Path, data: dict[str, Any] | None, findings: list[Finding]) -> list[dict[str, Any]]`

### `hooks.post_generation.validate_visual_report`

- Kind: `function`
- Visibility: `public`
- Source: `hooks/post_generation.py:215`
- Signature: `validate_visual_report(path: Path, data: dict[str, Any] | None, findings: list[Finding]) -> None`

### `hooks.post_generation.validate_digests`

- Kind: `function`
- Visibility: `public`
- Source: `hooks/post_generation.py:236`
- Signature: `validate_digests(artifacts: dict[str, tuple[Path, dict[str, Any] | None]], findings: list[Finding]) -> str | None`

### `hooks.post_generation.route_shell_reason`

- Kind: `function`
- Visibility: `public`
- Source: `hooks/post_generation.py:248`
- Signature: `route_shell_reason(stats: PageStats) -> str | None`

### `hooks.post_generation.validate_simple`

- Kind: `function`
- Visibility: `public`
- Source: `hooks/post_generation.py:264`
- Signature: `validate_simple(path: Path, pages: list[dict[str, Any]], findings: list[Finding]) -> None`

### `hooks.post_generation.extract_trace_root`

- Kind: `function`
- Visibility: `public`
- Source: `hooks/post_generation.py:282`
- Signature: `extract_trace_root(text: str, attribute_start: int) -> str`

Extract the balanced HTML/JSX element carrying data-trace-page.

### `hooks.post_generation.validate_scaffold`

- Kind: `function`
- Visibility: `public`
- Source: `hooks/post_generation.py:304`
- Signature: `validate_scaffold(path: Path, pages: list[dict[str, Any]], findings: list[Finding]) -> None`

### `hooks.post_generation.validate_pencil`

- Kind: `function`
- Visibility: `public`
- Source: `hooks/post_generation.py:347`
- Signature: `validate_pencil(path: Path, data: dict[str, Any] | None, pages: list[dict[str, Any]], digest: str | None, findings: list[Finding]) -> None`

### `hooks.post_generation.validate_sketch`

- Kind: `function`
- Visibility: `public`
- Source: `hooks/post_generation.py:421`
- Signature: `validate_sketch(root: Path) -> list[Finding]`

### `hooks.post_generation.validate_need_auto`

- Kind: `function`
- Visibility: `public`
- Source: `hooks/post_generation.py:466`
- Signature: `validate_need_auto(root: Path) -> list[Finding]`

### `hooks.post_generation.make_report`

- Kind: `function`
- Visibility: `public`
- Source: `hooks/post_generation.py:494`
- Signature: `make_report(status: str, skill: str, root: Path, findings: list[Finding]) -> dict[str, Any]`

### `hooks.post_generation.validate`

- Kind: `function`
- Visibility: `public`
- Source: `hooks/post_generation.py:504`
- Signature: `validate(skill: str, root: Path, auto: bool = False) -> tuple[int, dict[str, Any]]`

### `hooks.post_generation.main`

- Kind: `function`
- Visibility: `public`
- Source: `hooks/post_generation.py:522`
- Signature: `main() -> None`

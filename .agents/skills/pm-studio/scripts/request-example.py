"""Read literal curl/Python request examples without executing their code or network calls."""

import ast
import json
import shlex
import sys
from urllib.parse import parse_qs, urlencode, urlparse


def read_request(language: str, code: str) -> dict:
    """Extract a supported literal request; reject expressions instead of guessing values."""
    if language == "curl":
        tokens = shlex.split(code.replace("\\\n", " "))
        if not tokens or tokens.pop(0) != "curl":
            raise ValueError("expected one curl command")
        method, url, headers, body = "GET", None, {}, None
        while tokens:
            token = tokens.pop(0)
            if token in ("-X", "--request"):
                method = tokens.pop(0)
            elif token in ("-H", "--header"):
                key, value = tokens.pop(0).split(":", 1)
                headers[key.lower()] = value.strip()
            elif token in ("-d", "--data", "--data-raw", "--data-binary", "--json"):
                body = json.loads(tokens.pop(0))
                if method == "GET":
                    method = "POST"
                if token == "--json":
                    headers["content-type"] = "application/json"
            elif token.startswith(("https://", "http://")) and url is None:
                url = token
            else:
                raise ValueError(f"unsupported curl token: {token}")
    elif language == "python":
        tree = ast.parse(code)
        calls = [node for node in ast.walk(tree) if isinstance(node, ast.Call)
                 and isinstance(node.func, ast.Attribute) and isinstance(node.func.value, ast.Name)
                 and node.func.value.id == "requests" and node.func.attr in ("get", "post", "put", "patch", "delete")]
        if len(calls) != 1:
            raise ValueError("expected one literal requests call")
        call = calls[0]
        if len(call.args) > 1 or any(arg.arg is None for arg in call.keywords):
            raise ValueError("unsupported request arguments")
        options = {arg.arg: ast.literal_eval(arg.value) for arg in call.keywords}
        url = ast.literal_eval(call.args[0]) if call.args else options.pop("url")
        method = call.func.attr.upper()
        headers = {key.lower(): value for key, value in options.pop("headers", {}).items()}
        params = options.pop("params", {})
        if params:
            url += ("&" if "?" in url else "?") + urlencode(params)
        body = options.pop("json", None)
        if body is not None:
            headers["content-type"] = "application/json"
        if "data" in options:
            if body is not None:
                raise ValueError("both data and json supplied")
            body = json.loads(options.pop("data"))
        options.pop("timeout", None)
        if options:
            raise ValueError(f"unsupported request options: {list(options)}")
    else:
        raise ValueError("supported languages: curl, python")
    if not isinstance(url, str):
        raise ValueError("request URL is missing")
    parsed = urlparse(url)
    if parsed.scheme not in ("https", "http") or not parsed.hostname:
        raise ValueError("request URL must be absolute")
    return {"method": method.upper(), "path": parsed.path,
            "query": parse_qs(parsed.query, keep_blank_values=True), "headers": headers, "body": body}


if __name__ == "__main__":
    try:
        request = json.load(sys.stdin)
        print(json.dumps(read_request(request["language"], request["code"]), ensure_ascii=False))
    except (ValueError, KeyError, IndexError, TypeError, SyntaxError) as error:
        print(str(error), file=sys.stderr)
        sys.exit(1)

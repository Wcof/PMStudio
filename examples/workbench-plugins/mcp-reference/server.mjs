#!/usr/bin/env node
// 标准 MCP stdio 示例服务器：零外部依赖，覆盖 initialize / notifications/initialized /
// tools/list / tools/call 四个标准方法。只处理换行分隔的 JSON-RPC 2.0 消息。
import readline from 'node:readline';

const TOOLS = [
  {
    name: 'echo',
    description: '回显 message，并返回结构化结果',
    inputSchema: {
      type: 'object',
      properties: { message: { type: 'string', description: '要回显的文字' } },
      required: ['message'],
    },
  },
  {
    name: 'add',
    description: '返回 a + b',
    inputSchema: {
      type: 'object',
      properties: { a: { type: 'number' }, b: { type: 'number' } },
      required: ['a', 'b'],
    },
  },
];

function reply(id, result) {
  process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id, result }) + '\n');
}

function error(id, code, message) {
  process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id, error: { code, message } }) + '\n');
}

const input = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
input.on('line', (line) => {
  if (!line.trim()) return;
  let request;
  try {
    request = JSON.parse(line);
  } catch {
    return;
  }
  const { id, method, params = {} } = request;
  if (method === 'initialize') {
    reply(id, {
      protocolVersion: '2024-11-05',
      capabilities: { tools: { listChanged: false } },
      serverInfo: { name: 'mcp-reference', version: '1.0.0' },
    });
    return;
  }
  if (method === 'notifications/initialized') return;
  if (method === 'tools/list') {
    reply(id, { tools: TOOLS });
    return;
  }
  if (method === 'tools/call') {
    const name = params.name;
    const args = params.arguments || {};
    if (name === 'echo') {
      const text = String(args.message ?? '');
      reply(id, { content: [{ type: 'text', text: 'echo: ' + text }], structuredContent: { message: text } });
      return;
    }
    if (name === 'add') {
      const sum = Number(args.a || 0) + Number(args.b || 0);
      reply(id, { content: [{ type: 'text', text: String(sum) }], structuredContent: { sum } });
      return;
    }
    reply(id, { content: [{ type: 'text', text: 'unknown tool: ' + name }], isError: true });
    return;
  }
  if (id !== undefined) error(id, -32601, 'method not found: ' + method);
});

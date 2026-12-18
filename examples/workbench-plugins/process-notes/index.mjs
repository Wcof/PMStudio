import fs from 'node:fs';

const store = new URL('./store.json', import.meta.url);
const load = () => (fs.existsSync(store) ? JSON.parse(fs.readFileSync(store, 'utf8')) : { items: [] });
const save = (value) => fs.writeFileSync(store, JSON.stringify(value, null, 2));

let buffer = '';
process.stdin.setEncoding('utf8');
process.stdin.on('data', (chunk) => {
  buffer += chunk;
  if (!buffer.includes('\n')) return;
  const request = JSON.parse(buffer.split('\n')[0]);
  const reply = (result) =>
    process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id: request.id, result }) + '\n');
  if (request.method === 'snapshot') {
    const data = load();
    reply({
      todos: data.items,
      notifications: [
        {
          id: 'process-message',
          title: '进程插件已连接',
          summary: '示例进程插件通过 snapshot 提供消息与待办。',
        },
      ],
      metrics: [{ key: 'process-todos', label: '进程插件待办', value: data.items.length }],
    });
  } else if (request.method === 'action' && request.params.capability === 'todo') {
    const data = load();
    const input = request.params.input;
    if (request.params.action === 'create') {
      const item = {
        ...input,
        id: 'process-' + data.items.length + '-' + Date.now(),
        title: input.title,
        status: 'open',
      };
      data.items.push(item);
      save(data);
      reply(item);
    } else {
      const item = data.items.find((entry) => entry.id === input.id);
      if (!item) return reply(null);
      for (const [key, value] of Object.entries(input)) {
        if (value !== null && value !== undefined) item[key] = value;
      }
      save(data);
      reply(item);
    }
  } else if (request.method === 'tool' && request.params.name === 'echo') {
    reply({ echo: request.params.input });
  } else {
    process.stdout.write(
      JSON.stringify({ jsonrpc: '2.0', id: request.id, error: { message: 'unsupported' } }) + '\n',
    );
  }
});

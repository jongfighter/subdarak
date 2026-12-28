// node crates/gui/dev/preview.mjs
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';

createServer(async (request, response) => {
  const path = new URL(request.url, 'http://localhost').pathname;
  const file = path === '/' ? 'index.html' : path.slice(1);
  const type = { css: 'text/css', js: 'text/javascript', html: 'text/html' }[file.split('.').pop()];
  try {
    const url = new URL(file === 'bridge.js' ? file : '../ui/' + file, import.meta.url);
    let body = await readFile(url, 'utf8');
    if (file === 'index.html') body = body.replace('</head>', '<script src="bridge.js"></script></head>');
    response.writeHead(200, { 'Content-Type': type + '; charset=utf-8' });
    response.end(body);
  } catch {
    response.writeHead(404).end();
  }
}).listen(7148, '127.0.0.1', () => console.log('http://127.0.0.1:7148'));

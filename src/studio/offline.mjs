// 网络中断时只提供静态首页和样式。任何 API、原型、截图和会话数据都不缓存。
const cacheName = 'pm-studio-home-v1';
self.addEventListener('install', (event) =>
  event.waitUntil(
    (async () => {
      const cache = await caches.open(cacheName);
      await cache.addAll(['/', '/studio.css']);
      await self.skipWaiting();
    })(),
  ),
);
self.addEventListener('activate', (event) => event.waitUntil(self.clients.claim()));
self.addEventListener('fetch', (event) => {
  const url = new URL(event.request.url);
  if (event.request.method !== 'GET' || url.origin !== location.origin || url.search) return;
  if (url.pathname === '/studio.css' || (url.pathname === '/' && event.request.mode === 'navigate'))
    event.respondWith(
      fetch(event.request).catch(async () => (await caches.open(cacheName)).match(url.pathname)),
    );
});

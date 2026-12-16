/** "Web Proxy" or "MTProto" with the server it points to. */
export function telegramLabel(link: string): { kind: string; server: string } {
  const query = new URLSearchParams(link.slice(link.indexOf('?') + 1));
  const server = query.get('server') ?? '';
  const port = query.get('port');
  if (/t\.me\/webproxy/i.test(link)) return { kind: 'Web Proxy', server };
  if (/socks/i.test(link)) return { kind: 'SOCKS5', server: port ? `${server}:${port}` : server };
  return { kind: 'MTProto', server: port ? `${server}:${port}` : server };
}

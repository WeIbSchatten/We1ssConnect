import { telegramLabel } from './telegram';

test('Telegram proxies are labelled by kind and server', () => {
  expect(telegramLabel('tg://proxy?server=mt.example.com&port=8443&secret=ee00')).toEqual({
    kind: 'MTProto',
    server: 'mt.example.com:8443',
  });
  expect(telegramLabel('https://t.me/webproxy?server=proxy.example.com&secret=abc')).toEqual({
    kind: 'Web Proxy',
    server: 'proxy.example.com',
  });
});

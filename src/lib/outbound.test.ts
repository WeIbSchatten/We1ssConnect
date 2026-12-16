import { serverAddress } from './outbound';

test('a server shows its address whatever the protocol calls it', () => {
  expect(serverAddress({ protocol: 'vless', settings: { address: 'example.com', port: 443 } })).toBe('example.com:443');
  expect(serverAddress({ protocol: 'vmess', settings: { vnext: [{ address: 'a.b', port: 8443 }] } })).toBe('a.b:8443');
  expect(serverAddress({ protocol: 'vless', settings: { address: '[2001:db8::1]', port: '8443' } })).toBe('[2001:db8::1]:8443');
  expect(serverAddress({ protocol: 'freedom' })).toBe('');
});

import { helpArticles } from './help';

jest.mock('xray-vpn', () => ({}));

const ids = (platform: 'android' | 'desktop') => helpArticles(platform).map((a) => a.id);

test('android help explains the kill switch and the system lockdown, not desktop modes', () => {
  expect(ids('android')).toEqual(['killSwitch', 'lockdown', 'limits']);
});

test('desktop help explains the modes, admin rights and the kill switch, not the Android lockdown', () => {
  expect(ids('desktop')).toEqual(['modes', 'admin', 'killSwitch', 'limits']);
});

import { helpArticles, type HelpPlatform } from './help';

jest.mock('xray-vpn', () => ({}));

const ids = (platform: HelpPlatform) => helpArticles(platform).map((a) => a.id);

test('android help explains the kill switch and the system lockdown, not desktop modes', () => {
  expect(ids('android')).toEqual(['killSwitch', 'lockdown', 'limits']);
});

test('an iPhone has neither the Android lockdown nor desktop modes', () => {
  expect(ids('ios')).toEqual(['killSwitch', 'limits']);
});

test('desktop help explains the modes, admin rights and the kill switch, not the Android lockdown', () => {
  expect(ids('desktop')).toEqual(['modes', 'admin', 'killSwitch', 'limits']);
});

import { parseEntries } from './rules';

test('categories, prefixed and plain domains, addresses and subnets', () => {
  expect(
    parseEntries([
      'geosite:ru-blocked',
      'GeoSite:YouTube',
      'geoip:telegram',
      'domain:example.com',
      'full:www.example.org',
      'keyword:tracker',
      'regexp:^ads\\.',
      'Example.NET',
      '*.cdn.example',
      '1.2.3.4',
      '10.0.0.0/8',
      '2001:db8::/32',
      '',
      '# a comment',
    ]),
  ).toEqual({
    domain: [
      'geosite:ru-blocked',
      'geosite:youtube',
      'domain:example.com',
      'full:www.example.org',
      'keyword:tracker',
      'regexp:^ads\\.',
      'domain:example.net',
      'domain:cdn.example',
    ],
    ip: ['geoip:telegram', '1.2.3.4', '10.0.0.0/8', '2001:db8::/32'],
    invalid: [],
  });
});

test('broken entries are reported, not passed to Xray', () => {
  expect(parseEntries(['geosite:', 'geoip:google@cn', 'not a domain', 'geosite:a b', '999.1.1.1']).invalid).toEqual([
    'geosite:',
    'geoip:google@cn',
    'not a domain',
    'geosite:a b',
    '999.1.1.1',
  ]);
});

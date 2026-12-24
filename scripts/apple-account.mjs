// Prepares the Apple Developer account for a signed iOS build: registers the app and its VPN
// extension, turns on their capabilities, and says what only a person can do on Apple's site.
// Needs ASC_KEY_ID, ASC_ISSUER_ID and ASC_KEY_P8 (an App Store Connect API team key, role Admin).
import { createPrivateKey, sign } from 'node:crypto';
import { readFileSync } from 'node:fs';

const { ios } = JSON.parse(readFileSync(new URL('../app.json', import.meta.url), 'utf8')).expo;
const app = ios.bundleIdentifier;
const group = ios.infoPlist.We1ssAppGroup;
const CAPABILITIES = ['NETWORK_EXTENSIONS', 'APP_GROUPS'];

function env(name) {
  const value = process.env[name]?.replace(/^\uFEFF/, '').trim();
  if (!value) throw new Error(`the secret ${name} is empty`);
  return value;
}

function token() {
  const part = (value) => Buffer.from(JSON.stringify(value)).toString('base64url');
  const now = Math.floor(Date.now() / 1000);
  const body = [
    part({ alg: 'ES256', kid: env('ASC_KEY_ID'), typ: 'JWT' }),
    part({ iss: env('ASC_ISSUER_ID'), iat: now, exp: now + 600, aud: 'appstoreconnect-v1' }),
  ].join('.');
  const key = createPrivateKey(env('ASC_KEY_P8'));
  return `${body}.${sign('sha256', Buffer.from(body), { key, dsaEncoding: 'ieee-p1363' }).toString('base64url')}`;
}

const authorization = `Bearer ${token()}`;

async function api(path, data) {
  const answer = await fetch(`https://api.appstoreconnect.apple.com/v1/${path}`, {
    method: data ? 'POST' : 'GET',
    headers: { authorization, 'content-type': 'application/json' },
    body: data && JSON.stringify({ data }),
  });
  const body = await answer.json().catch(() => ({}));
  if (!answer.ok) {
    const why = body.errors?.map((e) => `${e.title}: ${e.detail}`).join('; ');
    throw new Error(`${path.split('?')[0]}: ${answer.status} ${why ?? ''}`);
  }
  return body.data;
}

/** Apple's filter also finds longer identifiers that start the same. */
async function find(path, field, value) {
  const found = await api(`${path}?filter[${field}]=${encodeURIComponent(value)}&limit=200`);
  return found.find((x) => x.attributes[field] === value);
}

async function register(identifier, name) {
  let id = (await find('bundleIds', 'identifier', identifier))?.id;
  if (!id) {
    id = (await api('bundleIds', { type: 'bundleIds', attributes: { identifier, name, platform: 'IOS' } })).id;
    console.log(`registered ${identifier}`);
  }
  const on = (await api(`bundleIds/${id}/bundleIdCapabilities`)).map((c) => c.attributes.capabilityType);
  for (const capabilityType of CAPABILITIES.filter((c) => !on.includes(c))) {
    await api('bundleIdCapabilities', {
      type: 'bundleIdCapabilities',
      attributes: { capabilityType },
      relationships: { bundleId: { data: { type: 'bundleIds', id } } },
    });
    console.log(`${identifier}: turned on ${capabilityType}`);
  }
  console.log(`${identifier}: ready`);
}

try {
  await register(app, 'We1ssConnect');
  await register(`${app}.tunnel`, 'We1ssConnect Tunnel');
  console.log(`The API cannot see App Groups: both identifiers must have ${group}.`);
  if (!(await find('apps', 'bundleId', app))) {
    throw new Error(`App Store Connect has no app for ${app}: create it under Apps, then run this again`);
  }
  console.log('App Store Connect: the app is there');
} catch (err) {
  console.log(`::error::${err.message}`);
  process.exitCode = 1;
}

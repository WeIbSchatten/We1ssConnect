// rule files are chosen and downloaded in Rust (rust/app-core/src/geo.rs).
import XrayVpn from 'xray-vpn';
import { call } from './native';
import { saved } from './store';

export async function updateGeo(_settings: unknown): Promise<number> {
  await saved();
  const at = await call<number>('update_geo');
  XrayVpn.setGeoUpdatedAt(at);
  return at;
}

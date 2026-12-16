// Desktop: rule files are chosen and downloaded in Rust (rust/app-core/src/geo.rs).
import XrayVpn from '../../modules/xray-vpn/index.web';
import { call } from './native.web';
import { saved } from './store.web';

export async function updateGeo(_settings: unknown): Promise<number> {
  await saved();
  const at = await call<number>('update_geo');
  XrayVpn.setGeoUpdatedAt(at);
  return at;
}

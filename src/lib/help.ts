import type { t } from './i18n';

type Key = Parameters<typeof t>[0];

export type HelpPlatform = 'android' | 'ios' | 'desktop';

export interface HelpArticle {
  id: string;
  title: Key;
  body: Key;
  platforms: HelpPlatform[];
}

const ARTICLES: HelpArticle[] = [
  { id: 'modes', title: 'helpModesTitle', body: 'helpModesBody', platforms: ['desktop'] },
  { id: 'admin', title: 'helpAdminTitle', body: 'helpAdminBody', platforms: ['desktop'] },
  { id: 'killSwitch', title: 'helpKillSwitchTitle', body: 'helpKillSwitchBody', platforms: ['android', 'ios', 'desktop'] },
  { id: 'lockdown', title: 'helpLockdownTitle', body: 'helpLockdownBody', platforms: ['android'] },
  { id: 'limits', title: 'helpLimitsTitle', body: 'helpLimitsBody', platforms: ['android', 'ios', 'desktop'] },
];

/** The Help screen's articles for this kind of device, in reading order. */
export function helpArticles(platform: HelpPlatform): HelpArticle[] {
  return ARTICLES.filter((a) => a.platforms.includes(platform));
}

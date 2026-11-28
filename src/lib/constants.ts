import { getVersion } from "@tauri-apps/api/app";

/** 产品显示名。中文名「工位电台」只用于首页、发布页和文档等介绍性文案。 */
export const APP_NAME = "DeskRadio";

/** 匿名模式的特殊账号 ID */
export const ANONYMOUS_ACCOUNT_ID = "anonymous";

let cachedVersion: string | null = null;

export async function getAppVersion(): Promise<string> {
  if (cachedVersion) return cachedVersion;
  cachedVersion = await getVersion();
  return cachedVersion;
}

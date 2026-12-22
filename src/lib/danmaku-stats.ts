import { formatNumber } from "@/i18n/format";
import type { DanmakuMessage } from "@/types/danmaku";

/** 紧凑数字（超过千位缩略，0 显示为空串） */
export function compactCount(value: number): string {
  return value > 0 ? formatNumber(value, { notation: "compact", maximumFractionDigits: 1 }) : "";
}

/** 本场礼物营收（金瓜子折人民币 + 醒目留言金额） */
export function computeGiftTotal(giftMessages: DanmakuMessage[]): number {
  let total = 0;
  for (const m of giftMessages) {
    if (m.type === "gift") {
      total += ((m.price ?? 0) * (m.count ?? 1)) / 1000; // 金瓜子 → 人民币
    } else if (m.type === "superChat") {
      total += m.price ?? 0; // SC price 已是人民币
    }
  }
  return total;
}

export function formatGiftTotal(giftTotal: number): string {
  return giftTotal > 0
    ? formatNumber(giftTotal, { style: "currency", currency: "CNY", currencyDisplay: "narrowSymbol" })
    : "";
}

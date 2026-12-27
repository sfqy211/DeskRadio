import { formatNumber } from "@/i18n/format";
import type { DanmakuMessage } from "@/types/danmaku";

/** 紧凑数字（超过千位缩略，0 显示为空串） */
export function compactCount(value: number): string {
  return value > 0 ? formatNumber(value, { notation: "compact", maximumFractionDigits: 1 }) : "";
}

/**
 * 单条消息实付营收（单位：毫元，1000 = ¥1，整数累加避免浮点误差）。
 *
 * - gift：忽略银瓜子免费礼物；优先用协议层归一化金额 priceNormalized（兼容单价与总价两种下发），
 *   缺失时按金瓜子单价 × 数量换算。
 * - superChat：price 已是人民币元。
 * - guard：price 为金瓜子单价 × 数量（与 @danmaku-kit/ui 价格胶囊口径一致），缺失时回退 priceNormalized。
 * - redEnvelopeStart / mvp：优先 priceNormalized，回退金瓜子 price。
 */
export function messageRevenueMilli(message: DanmakuMessage): number {
  switch (message.type) {
    case "gift": {
      if (message.coinType === "silver") return 0;
      if (
        typeof message.priceNormalized === "number" &&
        Number.isFinite(message.priceNormalized) &&
        message.priceNormalized > 0
      ) {
        return Math.round(message.priceNormalized * 1000);
      }
      const price = message.price ?? 0;
      const count = message.count ?? 1;
      return price > 0 && count > 0 ? Math.round(price * count) : 0;
    }
    case "superChat": {
      const yuan = message.price ?? message.priceNormalized ?? 0;
      return yuan > 0 && Number.isFinite(yuan) ? Math.round(yuan * 1000) : 0;
    }
    case "guard": {
      const price = message.price ?? 0;
      const count = message.count ?? 1;
      if (price > 0 && count > 0) {
        return Math.round(price * count);
      }
      if (
        typeof message.priceNormalized === "number" &&
        Number.isFinite(message.priceNormalized) &&
        message.priceNormalized > 0
      ) {
        return Math.round(message.priceNormalized * 1000);
      }
      return 0;
    }
    case "redEnvelopeStart":
    case "mvp": {
      if (
        typeof message.priceNormalized === "number" &&
        Number.isFinite(message.priceNormalized) &&
        message.priceNormalized > 0
      ) {
        return Math.round(message.priceNormalized * 1000);
      }
      const price = message.price ?? 0;
      return price > 0 ? Math.round(price) : 0;
    }
    default:
      return 0;
  }
}

/** 本场礼物营收（涵盖付费礼物、醒目留言、大航海与红包等，单位：人民币元） */
export function computeGiftTotal(giftMessages: DanmakuMessage[]): number {
  let totalMilli = 0;
  for (const m of giftMessages) {
    totalMilli += messageRevenueMilli(m);
  }
  return totalMilli / 1000;
}

export function formatGiftTotal(giftTotal: number, options?: { showZero?: boolean }): string {
  if (giftTotal <= 0 && !options?.showZero) return "";
  return formatNumber(Math.max(0, giftTotal), {
    style: "currency",
    currency: "CNY",
    currencyDisplay: "narrowSymbol",
  });
}

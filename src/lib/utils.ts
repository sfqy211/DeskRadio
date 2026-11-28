import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}

export { formatTimestamp, formatDateTime, parseBubbleColor } from "@danmaku-kit/ui/display";

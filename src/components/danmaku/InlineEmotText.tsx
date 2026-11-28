import {
  InlineEmotText as SharedInlineEmotText,
  type InlineEmotTextProps,
} from "@danmaku-kit/ui";
import { ProxiedImage } from "@/components/ui/ProxiedImage";

export { isEmoticonOnlyContent } from "@danmaku-kit/ui";

export function InlineEmotText(props: InlineEmotTextProps) {
  return <SharedInlineEmotText imageComponent={ProxiedImage} {...props} />;
}

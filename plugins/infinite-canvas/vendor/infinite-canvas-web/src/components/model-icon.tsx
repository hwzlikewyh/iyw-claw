import { Cpu } from "lucide-react";
import { modelOptionName } from "@/stores/use-config-store";
import { cn } from "@/lib/utils";

// 仅使用随包资源，模型网关无需向页面提供额外的图标下载权限。
const providers: Array<[RegExp, string, boolean?]> = [
    [/claude|anthropic/i, "/icons/claude.svg"],
    [/gemini|google|lyria|veo[- ]|imagen|nano[- ]?banana/i, "/icons/gemini.svg"],
    [/gpt|openai|sora|dall-e/i, "/icons/openai.svg", true],
    [/grok|\bxai\b/i, "/icons/grok.svg", true],
    [/deepseek|深度求索/i, "/icons/deepseek.svg"],
    [/glm|zhipu|智谱/i, "/icons/glm.svg"],
    [/doubao|seedream|seedance|豆包/i, "/icons/doubao.svg"],
    [/hailuo|minimax|海螺/i, "/icons/hailuo.svg"],
    [/kling|可灵/i, "/icons/kling.svg"],
    [/suno/i, "/icons/suno.svg", true],
    [/vidu/i, "/icons/vidu.svg"],
    [/(?:^|[^a-z])wan(?:x|[0-9]|\b)|万相/i, "/icons/wan.png"],
];

export function ModelIcon({ model, label = "" }: { model: string; label?: string }) {
    const name = modelOptionName(model) + " " + label;
    const match = providers.find(([pattern]) => pattern.test(name));
    if (!match) return <Cpu aria-hidden="true" className="size-4 shrink-0 opacity-70" />;
    return <img src={match[1]} alt="" className={cn("size-4 shrink-0 object-contain", match[2] && "dark:invert")} />;
}

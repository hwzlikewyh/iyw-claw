"use client"

import { useCallback, useEffect, useMemo, useState } from "react"
import {
  Cpu,
  Fingerprint,
  ImageIcon,
  Info,
  MessageSquare,
  Video,
} from "lucide-react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"

import { Button } from "@/components/ui/button"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Switch } from "@/components/ui/switch"
import {
  SettingRow,
  SettingSection,
  SettingsPageHeader,
  SettingsPageLayout,
} from "@/components/settings/settings-ui"
import {
  getCachedGatewayModels,
  refreshGatewayModels,
} from "@/lib/gateway-model-catalog"
import { parseGatewayModels } from "@/lib/gateway-model-parser"
import { listModelsByType } from "@/lib/api"
import {
  loadModelAvailability,
  modelAvailabilityStatus,
  useModelAvailability,
  saveModelAvailability,
  type GatewayModelKind,
  type ModelAvailabilityPayload,
} from "@/lib/model-availability"
import { toErrorMessage } from "@/lib/app-error"

const AUTO = "__auto__"
const KINDS: GatewayModelKind[] = ["chat", "image", "video"]

interface SettingModel {
  /** 仅作内部键值与保存用，界面上从不显示。 */
  id: string
  name: string
  description: string | null
  chips: string[]
}

const KIND_ICONS = {
  chat: MessageSquare,
  image: ImageIcon,
  video: Video,
} as const

function contextChip(tokens: number | null | undefined): string | null {
  if (!tokens || tokens <= 0) return null
  const wan = tokens / 10000
  return wan.toFixed(Number.isInteger(wan) ? 0 : 1)
}

function chatModels(
  t: ReturnType<typeof useTranslations<"DefaultModelsSettings">>
): SettingModel[] {
  return getCachedGatewayModels().map((model) => {
    const chips: string[] = []
    if (model.capabilities.vision) chips.push(t("capabilities.vision"))
    if (model.capabilities.toolCalling) chips.push(t("capabilities.tools"))
    if (model.capabilities.webSearch) chips.push(t("capabilities.web"))
    if (model.capabilities.audioInput) chips.push(t("capabilities.audio"))
    if (model.capabilities.structuredOutput)
      chips.push(t("capabilities.structured"))
    const wan = contextChip(model.contextWindow)
    if (wan) chips.push(t("capabilities.contextSuffix", { wan }))
    return {
      id: model.id,
      // 目录没有展示名时用类别名兜底：宁可同名，也不能把模型 ID 露到界面上。
      name:
        model.name && model.name !== model.id ? model.name : t("kinds.chat"),
      description: model.description,
      chips,
    }
  })
}

function mediaModels(
  t: ReturnType<typeof useTranslations<"DefaultModelsSettings">>,
  kind: "image" | "video",
  payload: unknown
): SettingModel[] {
  return parseGatewayModels(payload).flatMap((model) => {
    const chips: string[] = []
    if (kind === "image") {
      if (model.capabilities.imageGeneration)
        chips.push(t("capabilities.imageGeneration"))
      if (model.capabilities.imageEditing)
        chips.push(t("capabilities.imageEditing"))
      if (!chips.length) return []
    } else {
      if (!model.capabilities.videoGeneration) return []
      chips.push(t("capabilities.videoGeneration"))
    }
    return [
      {
        id: model.id,
        name:
          model.name && model.name !== model.id
            ? model.name
            : t(`kinds.${kind}`),
        description: model.description,
        chips,
      },
    ]
  })
}

function modelLabel(
  t: ReturnType<typeof useTranslations<"DefaultModelsSettings">>,
  kind: GatewayModelKind,
  models: SettingModel[],
  id: string | null
): string {
  if (!id) return t("selection.auto")
  // 目录里已经没有这个模型时不显示 ID，用类别名占位，行内另外标「已不在目录中」。
  return models.find((model) => model.id === id)?.name ?? t(`kinds.${kind}`)
}

export function DefaultModelsSettings() {
  const t = useTranslations("DefaultModelsSettings")
  const stored = useModelAvailability()
  const status = modelAvailabilityStatus()
  const [pending, setPending] = useState<ModelAvailabilityPayload | null>(null)
  const settings = pending ?? stored
  const [chat, setChat] = useState<SettingModel[]>([])
  const [image, setImage] = useState<SettingModel[]>([])
  const [video, setVideo] = useState<SettingModel[]>([])
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)
  // 完整读取设置后才能整份保存，避免用空快照清掉其他类别的默认值。
  const readOnly =
    loading || pending !== null || error !== null || status !== "ready"

  const load = useCallback(async () => {
    setLoading(true)
    setError(null)
    try {
      const [, imagePayload, videoPayload] = await Promise.all([
        refreshGatewayModels(),
        listModelsByType("image").catch((cause) => {
          console.warn("[DefaultModels] image catalog failed", cause)
          return null
        }),
        listModelsByType("video").catch((cause) => {
          console.warn("[DefaultModels] video catalog failed", cause)
          return null
        }),
        loadModelAvailability(),
      ])
      setChat(chatModels(t))
      setImage(imagePayload ? mediaModels(t, "image", imagePayload) : [])
      setVideo(videoPayload ? mediaModels(t, "video", videoPayload) : [])
    } catch (cause) {
      setError(toErrorMessage(cause))
    } finally {
      setLoading(false)
    }
  }, [t])

  useEffect(() => {
    void load()
  }, [load])

  const catalog = useMemo<Record<GatewayModelKind, SettingModel[]>>(
    () => ({ chat, image, video }),
    [chat, image, video]
  )

  // 返回是否真的存下去了：只有存成功才提示「已保存」，
  // 否则失败时用户会同时看到一条成功和一条失败提示。
  const persist = useCallback(
    async (next: ModelAvailabilityPayload): Promise<boolean> => {
      if (readOnly) return false
      setPending(next)
      try {
        await saveModelAvailability(next)
        return true
      } catch (cause) {
        toast.error(t("saveFailed", { message: toErrorMessage(cause) }))
        return false
      } finally {
        setPending(null)
      }
    },
    [readOnly, t]
  )

  const enabledFor = useCallback(
    (kind: GatewayModelKind, value: ModelAvailabilityPayload) =>
      value.auto[kind]
        ? catalog[kind]
        : catalog[kind].filter(
            (model) =>
              !value.disabled[kind].some(
                (id) => id.toLowerCase() === model.id.toLowerCase()
              )
          ),
    [catalog]
  )

  const setDefault = useCallback(
    async (kind: GatewayModelKind, value: string) => {
      const next: ModelAvailabilityPayload = {
        ...settings,
        defaults: {
          ...settings.defaults,
          [kind]: value === AUTO ? null : value,
        },
      }
      // 保存期间控件是禁用的，所以这里不会与另一次保存并发。
      if (!(await persist(next))) return
      toast.success(
        t("saved", {
          kind: t(`kinds.${kind}`),
          name:
            value === AUTO
              ? t("selection.auto")
              : modelLabel(t, kind, catalog[kind], value),
        })
      )
    },
    [catalog, persist, settings, t]
  )

  const setAuto = useCallback(
    async (kind: GatewayModelKind, enabled: boolean) => {
      const next: ModelAvailabilityPayload = {
        ...settings,
        auto: { ...settings.auto, [kind]: enabled },
      }
      if (!(await persist(next))) return
      toast.success(
        enabled
          ? t("autoOn", { kind: t(`kinds.${kind}`) })
          : t("autoOff", { kind: t(`kinds.${kind}`) })
      )
    },
    [persist, settings, t]
  )

  const setModelEnabled = useCallback(
    (kind: GatewayModelKind, id: string, enabled: boolean) => {
      const rest = settings.disabled[kind].filter(
        (item) => item.toLowerCase() !== id.toLowerCase()
      )
      const next: ModelAvailabilityPayload = {
        ...settings,
        disabled: {
          ...settings.disabled,
          [kind]: enabled ? rest : [...rest, id],
        },
      }
      // 单个开关不弹提示：一次点好几个时满屏提示反而看不清结果，失败才有提示。
      void persist(next)
    },
    [persist, settings]
  )

  const setAll = useCallback(
    async (kind: GatewayModelKind, enabled: boolean) => {
      const next: ModelAvailabilityPayload = {
        ...settings,
        disabled: {
          ...settings.disabled,
          [kind]: enabled ? [] : catalog[kind].map((model) => model.id),
        },
      }
      if (!(await persist(next))) return
      toast.success(
        enabled
          ? t("allEnabled", { kind: t(`kinds.${kind}`) })
          : t("allDisabled", { kind: t(`kinds.${kind}`) })
      )
    },
    [catalog, persist, settings, t]
  )

  return (
    <SettingsPageLayout>
      <SettingsPageHeader
        icon={Cpu}
        title={t("title")}
        description={t("description")}
        action={
          <Button
            variant="ghost"
            size="sm"
            type="button"
            disabled={loading || pending !== null}
            onClick={() => void load()}
          >
            {t("refresh")}
          </Button>
        }
      />

      {error && (
        <div className="flex items-start gap-2 rounded-lg border border-destructive/30 bg-destructive/5 px-3 py-2 text-xs text-destructive">
          <Info className="mt-0.5 h-3.5 w-3.5 shrink-0" />
          <span className="flex-1">{t("loadFailed", { message: error })}</span>
          <Button
            variant="ghost"
            size="sm"
            type="button"
            onClick={() => void load()}
          >
            {t("retry")}
          </Button>
        </div>
      )}

      <SettingSection
        icon={Fingerprint}
        title={t("selection.title")}
        description={t("selection.description")}
      >
        {KINDS.map((kind) => {
          const current = settings.defaults[kind]
          const enabled = enabledFor(kind, settings)
          const known = catalog[kind].some((model) => model.id === current)
          const isDisabled =
            current !== null && !enabled.some((model) => model.id === current)
          return (
            <SettingRow
              key={kind}
              title={t(`selection.${kind}`)}
              description={t(`selection.${kind}Description`)}
            >
              <div className="flex items-center gap-2">
                {current && !known && !loading && (
                  <span className="text-[11px] text-amber-600 dark:text-amber-500">
                    {t("selection.removed")}
                  </span>
                )}
                {current && known && isDisabled && (
                  <span className="text-[11px] text-amber-600 dark:text-amber-500">
                    {t("selection.disabled")}
                  </span>
                )}
                <Select
                  value={status === "ready" ? (current ?? AUTO) : ""}
                  disabled={readOnly}
                  onValueChange={(value) => {
                    if (value) void setDefault(kind, value)
                  }}
                >
                  <SelectTrigger className="h-8 w-56 text-xs" size="sm">
                    <SelectValue
                      placeholder={status === "loading" ? "…" : "—"}
                    />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value={AUTO}>{t("selection.auto")}</SelectItem>
                    {enabled.map((model) => (
                      <SelectItem key={model.id} value={model.id}>
                        {model.name}
                      </SelectItem>
                    ))}
                    {current &&
                      !enabled.some((model) => model.id === current) && (
                        <SelectItem value={current}>
                          {modelLabel(t, kind, catalog[kind], current)}
                        </SelectItem>
                      )}
                  </SelectContent>
                </Select>
              </div>
            </SettingRow>
          )
        })}
      </SettingSection>

      <SettingSection
        icon={Video}
        title={t("enabled.title")}
        description={t("enabled.description")}
      >
        {KINDS.map((kind) => {
          const Icon = KIND_ICONS[kind]
          const models = catalog[kind]
          const auto = settings.auto[kind]
          const enabledCount = enabledFor(kind, settings).length
          return (
            <div key={kind} className="px-4 py-3">
              <div className="flex items-center gap-2">
                <Icon className="h-3.5 w-3.5 text-muted-foreground" />
                <span className="text-sm font-medium">
                  {t(`kinds.${kind}`)}
                </span>
                <span className="text-xs text-muted-foreground">
                  {models.length
                    ? t("enabled.count", {
                        enabled: enabledCount,
                        total: models.length,
                      })
                    : t("enabled.noModels")}
                </span>
                <div className="ml-auto flex items-center gap-2">
                  <span className="text-[11px] text-muted-foreground">
                    {t("enabled.auto")}
                  </span>
                  <Switch
                    checked={auto}
                    disabled={readOnly}
                    onCheckedChange={(checked) => setAuto(kind, checked)}
                  />
                </div>
              </div>

              {models.length === 0 ? (
                <p className="mt-1.5 text-xs text-muted-foreground">
                  {t("enabled.noModelsDescription", {
                    kind: t(`kinds.${kind}`),
                  })}
                </p>
              ) : (
                <>
                  <div className="mt-1 flex items-center gap-3 text-xs">
                    <span className="text-muted-foreground">
                      {auto ? t("enabled.autoLocked") : t("enabled.manual")}
                    </span>
                    <button
                      type="button"
                      className="ml-auto underline underline-offset-2 disabled:opacity-50"
                      disabled={auto || readOnly}
                      onClick={() => setAll(kind, true)}
                    >
                      {t("enabled.enableAll")}
                    </button>
                    <button
                      type="button"
                      className="underline underline-offset-2 disabled:opacity-50"
                      disabled={auto || readOnly}
                      onClick={() => setAll(kind, false)}
                    >
                      {t("enabled.disableAll")}
                    </button>
                  </div>
                  <ul className="mt-2 space-y-1">
                    {models.map((model) => {
                      const on = enabledFor(kind, settings).some(
                        (item) => item.id === model.id
                      )
                      return (
                        <li
                          key={model.id}
                          className="flex items-center gap-2 rounded-md px-1 py-1 hover:bg-muted/40"
                        >
                          <div className="min-w-0 flex-1">
                            <div className="truncate text-xs font-medium">
                              {model.name}
                            </div>
                            {model.description && (
                              <p className="truncate text-[11px] text-muted-foreground">
                                {model.description}
                              </p>
                            )}
                          </div>
                          <Switch
                            checked={auto || on}
                            disabled={readOnly || auto}
                            onCheckedChange={(checked) =>
                              setModelEnabled(kind, model.id, checked)
                            }
                          />
                        </li>
                      )
                    })}
                  </ul>
                </>
              )}
            </div>
          )
        })}
      </SettingSection>

      <p className="flex items-start gap-1.5 px-1 text-xs leading-5 text-muted-foreground">
        <Info className="mt-0.5 h-3.5 w-3.5 shrink-0" />
        {t("footnote")}
      </p>
    </SettingsPageLayout>
  )
}

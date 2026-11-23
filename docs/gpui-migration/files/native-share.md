# native-share

| 源文件 | 子组件 | 状态与副作用 | 交互 | 直接命令或订阅 |
| --- | --- | --- | --- | --- |
| [src/components/native-share/native-share-button.tsx](../../../src/components/native-share/native-share-button.tsx) | `Button`、`MessageSquare` | `useTranslations`、`useSyncExternalStore`、`useState`、`useEffect` | `onClick` | — |
| [src/components/native-share/native-share-inbox.tsx](../../../src/components/native-share/native-share-inbox.tsx) | `Dialog`、`DialogContent`、`DialogHeader`、`DialogTitle`、`MessageSquare`、`DialogDescription`、`InboxToolbar`、`BatchList`、`BatchPreview`、`ConversationTarget`、`Button`、`Upload`、`RefreshCw`、`Loader2` | `useNativeShareInbox`、`useId` | `onOpenChange`、`onClick`、`onChange` | — |
| [src/components/native-share/native-share-settings.tsx](../../../src/components/native-share/native-share-settings.tsx) | `SettingSection`、`SettingRow`、`Button`、`Loader2`、`NativeShareButton` | `useState`、`useSyncExternalStore`、`useCallback`、`useEffect`、`useTranslations`、`useNativeShareSettings` | `onClick` | — |

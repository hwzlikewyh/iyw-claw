# workspace

| 源文件 | 子组件 | 状态与副作用 | 交互 | 直接命令或订阅 |
| --- | --- | --- | --- | --- |
| [src/components/workspace/conversation-window-gate.tsx](../../../src/components/workspace/conversation-window-gate.tsx) | `Loader2`、`TransferLoading` | `useTranslations`、`useAcpActions`、`useConnectionStore`、`useAppWorkspaceStore`、`useState`、`useRef`、`useEffect`、`useWindowInitialization`、`useMoveWindow` | — | `finish_conversation_window` |
| [src/components/workspace/deep-link-bootstrap.tsx](../../../src/components/workspace/deep-link-bootstrap.tsx) | — | `useAppWorkspaceStore`、`useTabStore`、`useTabActions`、`useRef`、`useEffect`、`useWorkbenchRoute`、`useCallback` | — | `workspace://focus-conversation` |
| [src/components/workspace/detached-conversation-shell.tsx](../../../src/components/workspace/detached-conversation-shell.tsx) | `AppTitleBar`、`DetachedTitle`、`PanelLeftOpen`、`AppToaster` | `useTranslations`、`useTabStore` | `onDragStart`、`onDragEnd`、`onClick` | — |
| [src/components/workspace/model-catalog-bootstrap.tsx](../../../src/components/workspace/model-catalog-bootstrap.tsx) | `AuthenticatedModelCatalogBootstrap` | `useIywAccount`、`useSortedAvailableAgents`、`useEffect` | — | — |

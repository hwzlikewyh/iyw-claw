# merge

| 源文件 | 子组件 | 状态与副作用 | 交互 | 直接命令或订阅 |
| --- | --- | --- | --- | --- |
| [src/components/merge/merge-workspace.tsx](../../../src/components/merge/merge-workspace.tsx) | `ResizablePanelGroup`、`ResizablePanel`、`ScrollArea`、`Check`、`FileWarning`、`ResizableHandle`、`Loader2`、`ThreePaneMergeEditor`、`Button`、`X`、`CheckCheck` | `useTranslations`、`useState`、`useRef`、`useEffect`、`useCallback` | `onClick`、`onContentChange`、`onConflictStatusChange` | — |
| [src/components/merge/three-pane-merge-editor.tsx](../../../src/components/merge/three-pane-merge-editor.tsx) | `CheckCheck`、`Button`、`ArrowRight`、`ArrowLeft`、`ResizablePanelGroup`、`ResizablePanel`、`MonacoEditor`、`ArrowGutter`、`ResizableHandle` | `useTranslations`、`useMonacoThemeSync`、`useZoomLevel`、`useEditorFont`、`useSyncScroll`、`useRef`、`useState`、`useMemo`、`useEffect`、`useCallback` | `onClick`、`onMount`、`onApply` | — |

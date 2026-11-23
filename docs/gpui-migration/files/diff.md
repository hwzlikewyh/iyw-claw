# diff

| 源文件 | 子组件 | 状态与副作用 | 交互 | 直接命令或订阅 |
| --- | --- | --- | --- | --- |
| [src/components/diff/diff-viewer.tsx](../../../src/components/diff/diff-viewer.tsx) | `ChevronLeft`、`ChevronRight`、`MonacoDiffEditor` | `useMonacoThemeSync`、`useZoomLevel`、`useEditorFont`、`useRef`、`useState`、`useCallback`、`useMemo` | `onClick`、`onMount` | — |
| [src/components/diff/unified-diff-preview.tsx](../../../src/components/diff/unified-diff-preview.tsx) | `FilePathLink`、`ScrollArea`、`NewFileLines`、`HunkSeparator`、`HunkLines`、`DiffFileSection` | `useTranslations`、`useState`、`useMemo`、`useActiveFolder` | `onClick` | — |

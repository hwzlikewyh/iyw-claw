# terminal

| 源文件 | 子组件 | 状态与副作用 | 交互 | 直接命令或订阅 |
| --- | --- | --- | --- | --- |
| [src/components/terminal/terminal-panel.tsx](../../../src/components/terminal/terminal-panel.tsx) | `TerminalTabBar`、`TerminalView` | `useTerminalContext` | `onProcessExited` | — |
| [src/components/terminal/terminal-tab-bar.tsx](../../../src/components/terminal/terminal-tab-bar.tsx) | `ContextMenu`、`ContextMenuTrigger`、`X`、`ContextMenuContent`、`ContextMenuItem`、`ContextMenuSeparator`、`TooltipProvider`、`Tooltip`、`TooltipTrigger`、`Button`、`Plus`、`TooltipContent`、`Minus` | `useTranslations`、`useTerminalContext`、`useActiveFolder`、`useAppWorkspaceStore`、`useMemo`、`useState`、`useRef` | `onClick`、`onMouseDown`、`onChange`、`onBlur`、`onKeyDown`、`onSelect` | — |
| [src/components/terminal/terminal-view.tsx](../../../src/components/terminal/terminal-view.tsx) | — | `useRef`、`useZoomLevel`、`useTerminalFont`、`useState`、`useEffect` | — | — |

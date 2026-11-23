# computer

| 源文件 | 子组件 | 状态与副作用 | 交互 | 直接命令或订阅 |
| --- | --- | --- | --- | --- |
| [src/components/computer/computer-indicator.tsx](../../../src/components/computer/computer-indicator.tsx) | `Button`、`Square` | `useTranslations`、`useIsMac`、`useComputerStore`、`useComputerStopKey`、`useState`、`useRef`、`useEffect`、`useLayoutEffect` | `onClick` | — |
| [src/components/computer/computer-marker.tsx](../../../src/components/computer/computer-marker.tsx) | `Glyph` | `useState`、`useEffect` | — | — |
| [src/components/computer/computer-sharing-actions.tsx](../../../src/components/computer/computer-sharing-actions.tsx) | `DropdownMenuItem`、`Loader2`、`Monitor`、`Square`、`SettingsSection`、`Button`、`ComputerWindowPicker` | `useTranslations`、`useComputerSharing` | `onSelect`、`onClick`、`onOpenChange` | — |
| [src/components/computer/computer-window-picker-parts/computer-window-picker.tsx](../../../src/components/computer/computer-window-picker-parts/computer-window-picker.tsx) | `Dialog`、`DialogContent`、`DialogHeader`、`DialogTitle`、`DialogDescription`、`Button`、`DropdownMenu`、`DropdownMenuTrigger`、`Loader2`、`Layers`、`ChevronDown`、`DropdownMenuContent`、`DropdownMenuItem`、`Eye`、`MousePointerClick`、`RotateCw`、`TriangleAlert`、`ScrollArea`、`ScreenCard`、`Skeleton`、`AppWindow`、`LevelControl`、`WindowTile`、`UnshareableWindows` | `useComputerWindowPickerState` | `onOpenChange`、`onClick`、`onSelect`、`onLevel` | — |
| [src/components/computer/computer-window-picker-parts/level-control.tsx](../../../src/components/computer/computer-window-picker-parts/level-control.tsx) | `Loader2` | `useTranslations` | `onClick` | — |
| [src/components/computer/computer-window-picker-parts/screen-card.tsx](../../../src/components/computer/computer-window-picker-parts/screen-card.tsx) | `ScreenShare`、`LevelControl` | `useTranslations` | `onLevel` | — |
| [src/components/computer/computer-window-picker-parts/thumbnail.tsx](../../../src/components/computer/computer-window-picker-parts/thumbnail.tsx) | `Image`、`Loader2`、`AppWindow` | `useComputerHostState`、`useComputerTransport`、`useEffect` | — | — |
| [src/components/computer/computer-window-picker-parts/unshareable-windows.tsx](../../../src/components/computer/computer-window-picker-parts/unshareable-windows.tsx) | `Collapsible`、`CollapsibleTrigger`、`ChevronRight`、`CollapsibleContent`、`ShieldOff` | — | `onOpenChange` | — |
| [src/components/computer/computer-window-picker-parts/window-tile.tsx](../../../src/components/computer/computer-window-picker-parts/window-tile.tsx) | `Thumbnail`、`LevelControl` | `useTranslations` | `onLevel` | — |
| [src/components/computer/computer-window-picker.tsx](../../../src/components/computer/computer-window-picker.tsx) | — | — | — | — |
| [src/components/computer/settings-layout.tsx](../../../src/components/computer/settings-layout.tsx) | `Label`、`Icon`、`SettingHeading`、`AlertCircle`、`Button`、`Loader2` | — | `onClick` | — |

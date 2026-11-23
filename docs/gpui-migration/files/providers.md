# providers

| 源文件 | 子组件 | 状态与副作用 | 交互 | 直接命令或订阅 |
| --- | --- | --- | --- | --- |
| [src/components/providers/required-update-gate.tsx](../../../src/components/providers/required-update-gate.tsx) | `Button`、`ArrowUpCircle`、`Loader2`、`AlertDialog`、`AlertDialogContent`、`AlertDialogHeader`、`AlertDialogMedia`、`ShieldAlert`、`AlertDialogTitle`、`AlertDialogDescription`、`GateDescription`、`AlertDialogFooter`、`GateAction` | `useState`、`useEffect`、`useTranslations`、`useLocale`、`useDeadlineClock` | `onClick`、`onOpenChange`、`onEscapeKeyDown`、`onStart`、`onRestart` | — |
| [src/components/providers/update-provider.tsx](../../../src/components/providers/update-provider.tsx) | `UpdateContext.Provider`、`RequiredUpdateGate` | `useTranslations`、`useState`、`useRef`、`useEffect`、`useCallback`、`useMemo`、`useContext` | `onStart`、`onRestart` | — |

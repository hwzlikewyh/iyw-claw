# share

| 源文件 | 子组件 | 状态与副作用 | 交互 | 直接命令或订阅 |
| --- | --- | --- | --- | --- |
| [src/components/share/conversation-share-button.tsx](../../../src/components/share/conversation-share-button.tsx) | `Tooltip`、`TooltipTrigger`、`Button`、`Share2`、`TooltipContent` | `useConversationShare` | `onClick` | — |
| [src/components/share/conversation-share-context.tsx](../../../src/components/share/conversation-share-context.tsx) | `ShareContext.Provider` | `useContext`、`useState`、`useShareComposer`、`useMemo` | — | — |
| [src/components/share/conversation-share-panel.tsx](../../../src/components/share/conversation-share-panel.tsx) | `SharePanelContent`、`ShareHeading`、`ShareHistory`、`ShareContent`、`ShareFooter`、`ShareSelectionToolbar`、`SharePreviewDialog`、`Dialog`、`DialogContent`、`DialogHeader`、`DialogTitle`、`DialogDescription`、`Input`、`Button`、`FileSelection`、`ShareThread` | `useConversationShare`、`useState` | `onHistory`、`onOpenChange`、`onEscapeKeyDown`、`onChange`、`onClick` | — |
| [src/components/share/public-share-boundary.tsx](../../../src/components/share/public-share-boundary.tsx) | `ThemeProvider`、`AppearanceProvider`、`TooltipProvider`、`AppToaster` | `usePathname` | — | — |
| [src/components/share/share-composer-controls.tsx](../../../src/components/share/share-composer-controls.tsx) | `Checkbox`、`Button`、`ShareSuccess`、`SelectionActions`、`PublishActions`、`Input` | `useState` | `onCheckedChange`、`onChange`、`onClick` | — |
| [src/components/share/share-file-card.tsx](../../../src/components/share/share-file-card.tsx) | `FileText`、`Button`、`Download`、`Dialog`、`DialogContent`、`DialogHeader`、`DialogTitle`、`FilePreview`、`SharedImagePreview`、`HtmlPreview`、`TextPreview`、`ExternalLink`、`ShareMessageText` | `useState`、`useSharedHtml`、`useEffect` | `onClick`、`onOpenChange`、`onError` | — |
| [src/components/share/share-history.tsx](../../../src/components/share/share-history.tsx) | `Button` | `useState`、`useEffect` | `onClick` | — |
| [src/components/share/share-image-export.tsx](../../../src/components/share/share-image-export.tsx) | `ImageCanvas`、`ShareThread` | `useRef`、`useState`、`useEffect` | — | — |
| [src/components/share/share-message-selection.tsx](../../../src/components/share/share-message-selection.tsx) | `Checkbox` | `useConversationShare` | `onCheckedChange` | — |
| [src/components/share/share-message-text.tsx](../../../src/components/share/share-message-text.tsx) | `MessageResponse` | `useMemo` | — | — |
| [src/components/share/share-selection-toolbar.tsx](../../../src/components/share/share-selection-toolbar.tsx) | `Checkbox`、`ToolbarActions`、`Button`、`X`、`ShareImageExport`、`ShareQRCode`、`ShareAction`、`Dialog`、`DialogContent`、`DialogHeader`、`DialogTitle`、`DialogDescription`、`QRCodeSVG`、`Icon` | `useShareActions`、`useState`、`useCallback` | `onCheckedChange`、`onClick`、`onOpenChange` | — |
| [src/components/share/share-thread.tsx](../../../src/components/share/share-thread.tsx) | `Message`、`MessageContent`、`AgentIcon`、`ShareMessageText`、`ShareFileCard` | — | — | — |
| [src/components/share/shared-conversation-page.tsx](../../../src/components/share/shared-conversation-page.tsx) | `Button`、`Share2`、`OpenAssistant`、`RefreshCw`、`ShareThread`、`ExternalLink` | `useState`、`useEffect`、`useShareValidity`、`useCallback` | `onClick` | — |

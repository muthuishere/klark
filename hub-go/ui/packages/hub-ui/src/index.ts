// @muthuishere/klark-hub-ui: the chat, terminal and sidebar of the klark hub as React components.
export type { ChatItem, ItemKind, ToolOp, Diff, DiffFile, Todo, Arg, Offer, Choice, Question, Blocked, ChatPayload, MachineInfo, Workspace, Tab, PaneInfo, Tree, MachineTree, FeedInfo } from './types';
export { httpTransport, TransportError, type Transport, type EventHandlers, type HttpTransportOptions } from './transport';
export { connectSSE, backoff, type SseOptions, type SseState } from './sse';
export { buildRows, mergeItems, pairCalls, phrase, groupPhrase, callVerb, diffTotals, relPath, opIcon, verb, toolIcon, type ChatRowModel, type ToolCall } from './chat';
export { offsets, computeWindow, atBottom, type WindowResult } from './windowing';
export {
  AGENT_KINDS, agentIcon, agentKey, agentKind, parseKinds, buildHierarchy, hasHierarchy, plainWorkspaceLabel, displayName, folderName, groupRows, highlight, isAgent, matches, matchScore, parseRecent, recentKey, rowScore, serializeRecent, touchRecent, paneAgent, paneCwd, paneId, paneStatus, statusRank, workspaceLabel,
  type AgentKind, type Group, type Row, type WsNode, type SessionNode, type MachineNode,
} from './panes';
export { defaultStorage, memoryStorage, webStorage, type Storage } from './storage';
export { useChat, type ChatData } from './useChat';
export { clearChatCache } from './chatCache';
export { ChatRow, OpenCtx, FileHrefCtx, CwdCtx, stripTags } from './components/ChatRow';
export { ChatView, type ChatViewHandle, type ChatViewProps } from './components/ChatView';
export { ChoiceBar, choiceKeys } from './components/ChoiceBar';
export { Composer, isAttachable, ATTACH_ACCEPT, slashMatches, type Attachment, type SlashCommand } from './components/Composer';
export { PaneHeader, type PaneHeaderProps } from './components/PaneHeader';
export { HubPane, type HubPaneProps, type HubPaneActions } from './components/HubPane';
export { Sidebar, type SidebarProps } from './components/Sidebar';
export { Terminal, decodeBase64, type TerminalHandle, type TerminalProps } from './components/Terminal';
export { VirtualList, type VirtualHandle } from './components/VirtualList';
export { IconBack, IconChat, IconFile, IconMore, IconPlus, IconSidebar, IconTerminal, IconUp } from './components/Icons';

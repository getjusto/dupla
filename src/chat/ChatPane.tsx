import {useEffect, useMemo, useState} from 'react'
import {ErrorBoundary} from '../components/ErrorBoundary.tsx'
import {NoticeArea} from '../components/NoticeArea.tsx'
import {ResizeHandle} from '../components/ResizeHandle.tsx'
import {copy} from '../copy.ts'
import {comeWithKeyboard} from '../files/keyboardVisit.ts'
import {app, toAppError} from '../lib/app.ts'
import {useApp, useWorkspace} from '../lib/appState.ts'
import {useChatItems} from '../lib/chatStore.ts'
import {MESSAGE_ZONE} from '../lib/dropZones.ts'
import {useMenuAction} from '../lib/menu.ts'
import {
  availableChoice,
  type ChatAgent,
  defaultChoice,
  readyAgents,
  rememberChoice,
  usagePage,
  useModels,
} from '../lib/models.ts'
import {draftId, panel, restorePanel, shownPages, tabIds, usePanel} from '../lib/panelStore.ts'
import {filesIn} from '../lib/references.ts'
import {isResult} from '../lib/results.ts'
import {useWatchResults} from '../lib/resultsStore.ts'
import {Panel} from '../panel/Panel.tsx'
import {MIN_PANEL_WIDTH, usePanelWidth} from '../panel/panelWidth.ts'
import {ConnectNotice} from '../projects/ConnectNotice.tsx'
import {useSidebar} from '../sidebar/sidebarLayout.ts'
import type {AppError, ModelChoice} from '../types/index.ts'
import {ChatHeader} from './ChatHeader.tsx'
import {Composer} from './Composer.tsx'
import {type ChatActions, ChatContext} from './chatContext.ts'
import {ModelPicker} from './ModelPicker.tsx'
import {NewChat} from './NewChat.tsx'
import {usePendingQuestion} from './pendingQuestion.ts'
import {Terminal} from './Terminal.tsx'
import {Timeline} from './Timeline.tsx'
import {TurnError, type WaysOut} from './TurnError.tsx'
import {isOf} from './turns.ts'

/** The chat in the middle and its browser at the right, each one a card. */
export function ChatPane({onSetUpAgent}: {onSetUpAgent: () => void}) {
  const {agents, chat, chats, selectChat, updateChat, forgetChat} = useApp()
  const workspace = useWorkspace()
  const [error, setError] = useState<AppError | null>(null)
  const sidebar = useSidebar()
  const panelWidth = usePanelWidth(sidebar.isOpen ? sidebar.width : 0)
  const lists = useModels(agents)
  const choice = chat && availableChoice(chat, lists)
  const items = useChatItems(chat?.id ?? '')
  const chatId = chat?.id ?? draftId(workspace.id)
  const state = usePanel(chatId)
  const shownId = chat?.id

  const isTerminal = chat?.agent === 'claudeTerminal'
  // What the assistant showed is in the messages: it can only come back with them.
  useEffect(() => {
    if (shownId && (items.length || isTerminal)) restorePanel(shownId, items)
  }, [shownId, items, isTerminal])

  useWatchResults(chats.some(({running}) => running))

  // biome-ignore lint/correctness/useExhaustiveDependencies: another chat starts clean
  useEffect(() => setError(null), [chat?.id])

  // The next message would ask the service of now for a model of another one.
  useEffect(() => {
    if (!chat || !choice || choice === chat) return
    app.chooseModel(chat.id, choice).then(updateChat, failure => setError(toAppError(failure)))
  }, [chat, choice, updateChat])

  // Where the business is managed and its site are there from the start.
  const {adminUrl, siteUrl} = workspace
  useEffect(() => {
    if (chat || !(adminUrl || siteUrl) || shownPages.has(workspace.id)) return
    shownPages.add(workspace.id)
    const draft = draftId(workspace.id)
    if (adminUrl && siteUrl) panel.leaveReady(draft, {url: siteUrl, title: copy.panel.ownSite})
    app.openTab(draft, adminUrl ?? siteUrl ?? null)
  }, [chat, adminUrl, siteUrl, workspace.id])

  const actions = useMemo<ChatActions>(
    () => ({
      chatId,
      openFile: path => {
        if (isResult(path)) panel.openFiles(chatId, path.replace(/\/$/, ''))
        // One of the person's: the panel only goes through what the assistant makes.
        else if (path.endsWith('/')) app.revealFile(workspace.id, path)
        else panel.openFile(chatId, path)
      },
      openFiles: folder => panel.openFiles(chatId, folder),
      openPage: url => panel.openPage(chatId, url),
      openView: (id, view) =>
        view.kind === 'website'
          ? panel.openPage(chatId, view.url)
          : panel.openView(chatId, id, view),
    }),
    [chatId, workspace.id],
  )

  const asked = items.findLast(item => isOf('question')(item) && item.content.status === 'waiting')
  const question = usePendingQuestion(
    asked && isOf('question')(asked)
      ? {itemId: asked.id, questions: asked.content.questions}
      : null,
    (itemId, answers) => {
      app.answer(itemId, answers).catch(failure => setError(toAppError(failure)))
    },
  )

  useMenuAction('files', () => {
    comeWithKeyboard()
    panel.openFiles(chatId)
  })
  useMenuAction('togglePanel', () => panel.setOpen(chatId, !state.isOpen))
  useMenuAction('widenPanel', () => panel.setWide(chatId, !state.isWide))
  useMenuAction('newTab', () => panel.select(chatId, null))
  useMenuAction('closeTab', () => {
    const isTab = tabIds(state).some(id => id === state.active)
    if (state.isOpen && isTab && state.active) panel.close(chatId, state.active)
    else app.closeWindow()
  })
  const isPanelAlone = state.isOpen && state.isWide
  // The pages of the browser are over the interface: a notice there wouldn't be seen.
  const isPageShown = state.pages.some(({id}) => id === state.active)
  const isNoticeInPanel = state.isOpen && !isPageShown && state.active !== null
  const lastStep = items.findLast(isOf('activity'))?.content
  const isAssistantHere = Boolean(chat?.running) && lastStep?.activity.kind === 'browser'
  const lastMessage = items.findLast(isOf('user'))?.content.text ?? null

  const start = async (choice: ModelChoice, message: string | null) => {
    setError(null)
    const draft = draftId(workspace.id)
    const created = await app.createChat(workspace.id, choice)
    // Before the message: the assistant uses the pages that are open as soon as it starts.
    await app.adoptTabs(draft, created.id)
    try {
      if (message) await app.sendMessage(created.id, message, filesIn(message))
    } catch (failure) {
      await app.adoptTabs(created.id, draft)
      await app.eraseChat(created.id)
      forgetChat(created.id)
      setError(toAppError(failure))
      return false
    }
    panel.adopt(draft, created.id)
    shownPages.delete(workspace.id)
    selectChat(created.id)
    return true
  }

  const send = async (message: string) => {
    if (!chat) return false
    setError(null)
    try {
      await app.sendMessage(chat.id, message, filesIn(message))
      return true
    } catch (failure) {
      setError(toAppError(failure))
      return false
    }
  }

  const usageUrl = chat && agents ? usagePage(agents, chat.agent) : undefined
  const other = chat && agents ? readyAgents(agents).find(agent => agent !== chat.agent) : undefined
  const ways = useMemo<WaysOut>(() => {
    const resume = async (message: string, agent?: ChatAgent) => {
      if (!shownId) return
      setError(null)
      try {
        if (agent) updateChat(await app.chooseModel(shownId, defaultChoice(agent)))
        await app.resumeTurn(shownId, filesIn(message))
      } catch (failure) {
        setError(toAppError(failure))
      }
    }
    return {
      usageUrl,
      other,
      onResume: message => resume(message),
      onSwitch: (agent, message) => resume(message, agent),
      onSetUpAgent,
    }
  }, [shownId, usageUrl, other, updateChat, onSetUpAgent])

  const choose = async (choice: ModelChoice) => {
    if (!chat) return
    try {
      updateChat(await app.chooseModel(chat.id, choice))
      rememberChoice(choice)
    } catch (failure) {
      setError(toAppError(failure))
    }
  }

  const showError = (failure: unknown) => setError(failure === null ? null : toAppError(failure))
  const notices = (
    <>
      <ConnectNotice workspace={workspace} />
      {error ? <TurnError error={error} message={null} ways={ways} /> : null}
    </>
  )

  return (
    <ChatContext value={actions}>
      <main
        data-drop-zone={MESSAGE_ZONE}
        data-find-place="chat"
        className={`relative min-w-80 flex-1 flex-col overflow-hidden rounded-xl bg-card shadow-card ${isPanelAlone ? 'hidden' : 'flex'}`}
      >
        <ChatHeader
          isPanelOpen={state.isOpen}
          onTogglePanel={() => panel.setOpen(chatId, !state.isOpen)}
        />
        {!chat ? (
          <NewChat
            lists={lists}
            onStart={start}
            onError={showError}
            onSetUpAgent={onSetUpAgent}
            notice={notices}
          />
        ) : chat.agent === 'claudeTerminal' ? (
          <div className="relative flex min-h-0 flex-1 flex-col">
            <Terminal key={chat.id} chatId={chat.id} onError={setError} />
            <div className="flex flex-col gap-2 px-4 pb-4 empty:hidden">{notices}</div>
          </div>
        ) : (
          <>
            <ErrorBoundary resetKey={chat.id}>
              <Timeline
                key={chat.id}
                chatId={chat.id}
                items={items}
                isRunning={chat.running}
                ways={ways}
              />
            </ErrorBoundary>
            <div className="mx-auto flex w-full max-w-184 flex-col gap-2 px-4 pb-4">
              {notices}
              <Composer
                key={chat.id}
                chatId={chat.id}
                isRunning={chat.running}
                question={question}
                lastMessage={lastMessage}
                picker={
                  <ModelPicker
                    choice={choice ?? chat}
                    lists={lists}
                    isAgentLocked={chat.running}
                    onChoose={choose}
                    onSetUp={onSetUpAgent}
                  />
                }
                onSend={send}
                onError={showError}
                onStop={chat.running ? () => app.stopTurn(chat.id) : undefined}
              />
            </div>
          </>
        )}
        {isNoticeInPanel ? null : <NoticeArea />}
      </main>
      {state.isOpen ? (
        <>
          {isPanelAlone ? null : (
            <ResizeHandle
              label={copy.panel.resize}
              side="right"
              width={panelWidth.width}
              min={MIN_PANEL_WIDTH}
              max={panelWidth.max}
              onResize={panelWidth.resize}
              onKeep={panelWidth.keep}
              onReset={panelWidth.reset}
            />
          )}
          <aside
            aria-label={copy.panel.title}
            data-find-place="panel"
            style={isPanelAlone ? undefined : {width: panelWidth.width}}
            className={`relative flex min-w-80 flex-col overflow-hidden rounded-xl bg-card shadow-card ${isPanelAlone ? 'flex-1' : 'shrink-0'}`}
          >
            <Panel chatId={chatId} state={state} isAssistantHere={isAssistantHere} />
            {isNoticeInPanel ? <NoticeArea className="top-24" /> : null}
          </aside>
        </>
      ) : null}
    </ChatContext>
  )
}

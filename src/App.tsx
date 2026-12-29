import {useCallback, useEffect, useState} from 'react'
import {ChatPane} from './chat/ChatPane.tsx'
import {ErrorBoundary, Trouble} from './components/ErrorBoundary.tsx'
import {Spinner} from './components/Spinner.tsx'
import {TooltipProvider} from './components/Tooltip.tsx'
import {WindowBar} from './components/WindowBar.tsx'
import {copy} from './copy.ts'
import {app} from './lib/app.ts'
import {AppStateContext, useAppState} from './lib/appState.ts'
import {useBadge} from './lib/badge.ts'
import {useMenuAction} from './lib/menu.ts'
import {draftId, shownPages} from './lib/panelStore.ts'
import {hasShortcutKey, isWindows} from './lib/system.ts'
import {AppItems} from './menus/AppItems.tsx'
import {ContextMenu} from './menus/ContextMenu.tsx'
import {useOwnMenus} from './menus/useOwnMenus.ts'
import {AddProject} from './projects/AddProject.tsx'
import {Welcome} from './projects/Welcome.tsx'
import {Palette} from './search/Palette.tsx'
import {OpenAccessDialog} from './settings/OpenAccessDialog.tsx'
import {RecoveredNotice} from './settings/RecoveredNotice.tsx'
import {SettingsDialog, type SettingsSection} from './settings/SettingsDialog.tsx'
import {Sidebar} from './sidebar/Sidebar.tsx'
import {SidebarButton} from './sidebar/SidebarButton.tsx'
import {SidebarLayoutContext, useSidebarLayout} from './sidebar/sidebarLayout.ts'
import type {InstallLink} from './types/index.ts'

export function App() {
  /** A new link, even the same one, replaces the dialog of the previous one. */
  const [adding, setAdding] = useState<{id: string; link: InstallLink} | null>(null)
  const [settings, setSettings] = useState<SettingsSection | null>(null)
  const [isWelcomeOpen, setIsWelcomeOpen] = useState(false)

  const add = useCallback((link: InstallLink) => {
    setSettings(null)
    setAdding({id: crypto.randomUUID(), link})
  }, [])
  const state = useAppState(add)
  const {workspaces, selectWorkspace, selectChat, workspace, chat, waitingChats, unreadChats} =
    state
  const sidebar = useSidebarLayout()
  const [isSearching, setIsSearching] = useState(false)
  useBadge(new Set([...waitingChats.keys(), ...unreadChats.keys()]).size)
  const {leave} = sidebar
  const isInProject = state.workspace !== null && !isWelcomeOpen
  const openSettings = useCallback(() => setSettings('assistants'), [])
  const openSearch = useCallback(() => setIsSearching(true), [])
  const openWelcome = useCallback(() => setIsWelcomeOpen(true), [])

  useOwnMenus()

  // Going to a chat or a project is what the floating list is for.
  // biome-ignore lint/correctness/useExhaustiveDependencies: only when the screen changes
  useEffect(() => leave(), [workspace?.id, chat?.id])

  useMenuAction('newChat', () => {
    if (!isInProject) return
    setIsSearching(false)
    setSettings(null)
    selectChat(null)
  })
  useMenuAction('search', () => isInProject && !settings && setIsSearching(known => !known))
  useEffect(() => {
    const go = (event: KeyboardEvent) => {
      const digit = Number(/^Digit([1-9])$/.exec(event.code)?.[1])
      const workspace = workspaces?.[digit - 1]
      if (!digit || !workspace || !hasShortcutKey(event) || event.shiftKey || event.altKey) return
      event.preventDefault()
      selectWorkspace(workspace.id)
    }
    document.addEventListener('keydown', go)
    return () => document.removeEventListener('keydown', go)
  }, [workspaces, selectWorkspace])
  useMenuAction('toggleSidebar', () => isInProject && sidebar.toggle())
  useMenuAction('settings', () => {
    if (!isInProject) return
    setIsSearching(false)
    openSettings()
  })

  useMenuAction('checkUpdates', () => {
    setIsSearching(false)
    openSettings()
    app.checkAppUpdate()
  })

  const open = useCallback(
    async (workspaceId: string, admin?: string | null) => {
      const hadPages = shownPages.has(workspaceId)
      // First, so the screen behind the dialog is already the project's.
      const chatId = await selectWorkspace(workspaceId)
      setIsWelcomeOpen(false)
      setAdding(null)
      // A new chat opens it by itself, the first time.
      if (admin && (chatId || hadPages)) app.openTab(chatId ?? draftId(workspaceId), admin)
    },
    [selectWorkspace],
  )

  const list = (
    <Sidebar onSearch={openSearch} onAddProject={openWelcome} onOpenSettings={setSettings} />
  )

  return (
    <AppStateContext value={state}>
      <TooltipProvider>
        <SidebarLayoutContext value={sidebar}>
          <ContextMenu
            items={
              isInProject ? <AppItems onSearch={openSearch} onOpenSettings={openSettings} /> : null
            }
          >
            <div className="flex h-full flex-col bg-canvas text-foreground antialiased">
              {isWindows ? (
                <WindowBar>{state.workspace && isInProject ? <SidebarButton /> : null}</WindowBar>
              ) : null}
              <div className="isolate min-h-0 flex-1">
                <ErrorBoundary>
                  {state.startError ? (
                    <Trouble
                      title={copy.trouble.start}
                      body={copy.trouble.startBody}
                      detail={state.startError.detail}
                      action={copy.common.retry}
                      onAction={state.startAgain}
                    />
                  ) : state.workspaces === null ? (
                    <div className="flex h-full items-center justify-center text-zinc-400">
                      <Spinner className="size-5" />
                    </div>
                  ) : state.workspace && isInProject ? (
                    <div
                      className={`flex h-full pr-2 ${isWindows ? 'pb-2' : 'py-2'} ${sidebar.isOpen ? '' : 'pl-2'}`}
                    >
                      {sidebar.isOpen ? list : null}
                      {sidebar.isFloating ? (
                        <>
                          {/* A click outside puts it away, as Esc and ⌘B do. */}
                          <div onPointerDown={sidebar.leave} className="fixed inset-0 z-20" />
                          <div
                            className={`animate-slide-in fixed bottom-0 left-0 z-20 flex rounded-r-xl bg-canvas py-2 shadow-popup ring-1 ring-zinc-950/8 ${isWindows ? 'top-10' : 'top-0'}`}
                          >
                            {list}
                          </div>
                        </>
                      ) : null}
                      <ChatPane key={state.workspace.id} onSetUpAgent={openSettings} />
                      {isSearching ? (
                        <Palette
                          onAddProject={openWelcome}
                          onOpenSettings={openSettings}
                          onClose={() => setIsSearching(false)}
                        />
                      ) : null}
                    </div>
                  ) : (
                    <Welcome
                      onLink={add}
                      onCreated={open}
                      onBack={state.workspace ? () => setIsWelcomeOpen(false) : null}
                    />
                  )}
                  {settings ? (
                    <SettingsDialog
                      section={settings}
                      onSection={setSettings}
                      onClose={() => setSettings(null)}
                    />
                  ) : null}
                  {adding ? (
                    <AddProject
                      key={adding.id}
                      link={adding.link}
                      onOpen={open}
                      onClose={() => setAdding(null)}
                    />
                  ) : null}
                  <RecoveredNotice />
                  {state.openAccess ? (
                    <OpenAccessDialog
                      access={state.openAccess}
                      onClose={() => state.setOpenAccess(null)}
                    />
                  ) : null}
                </ErrorBoundary>
              </div>
            </div>
          </ContextMenu>
        </SidebarLayoutContext>
      </TooltipProvider>
    </AppStateContext>
  )
}

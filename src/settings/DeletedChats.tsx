import {MessageCircle, Trash2, Undo2} from 'lucide-react'
import {useCallback, useEffect, useState} from 'react'
import {Button, IconButton} from '../components/Button.tsx'
import {ConfirmDialog} from '../components/Dialog.tsx'
import {ErrorNotice} from '../components/ErrorNotice.tsx'
import {MenuItem, MenuSeparator} from '../components/Menu.tsx'
import {copy} from '../copy.ts'
import {app} from '../lib/app.ts'
import {useApp} from '../lib/appState.ts'
import {momentText} from '../lib/dates.ts'
import {useAction} from '../lib/useAction.ts'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import type {Chat} from '../types/index.ts'

/** The chats that can still come back. */
export function DeletedChats({workspaceId}: {workspaceId: string}) {
  const {updateChat, forgetChat} = useApp()
  /** `null` while they load. */
  const [chats, setChats] = useState<Chat[] | null>(null)
  const [erasing, setErasing] = useState<Chat | null>(null)
  const {run, error} = useAction()

  const load = useCallback(async () => setChats(await app.deletedChats(workspaceId)), [workspaceId])
  // biome-ignore lint/correctness/useExhaustiveDependencies: only when it opens
  useEffect(() => {
    run(load)
  }, [load])

  const restore = (chat: Chat) =>
    run(async () => {
      updateChat(await app.restoreChat(chat.id))
      await load()
    })
  const erase = (chat: Chat) =>
    run(async () => {
      await app.eraseChat(chat.id)
      forgetChat(chat.id)
      setErasing(null)
      await load()
    })

  return (
    <div className="flex flex-col gap-3">
      <p className="text-sm text-pretty text-muted-foreground">{copy.deletedChats.help}</p>
      {error ? <ErrorNotice error={error} /> : null}
      {chats?.length === 0 ? (
        <p className="py-10 text-center text-sm text-muted-foreground">{copy.deletedChats.none}</p>
      ) : null}
      {chats?.length ? (
        <ul role="list" className="flex flex-col rounded-xl border border-border">
          {chats.map(chat => (
            <li key={chat.id} className="not-first:border-t not-first:border-border/70">
              <ContextMenu
                items={
                  <>
                    <MenuItem icon={<Undo2 className="size-4" />} onSelect={() => restore(chat)}>
                      {copy.deletedChats.restore}
                    </MenuItem>
                    <MenuSeparator />
                    <MenuItem
                      icon={<Trash2 className="size-4" />}
                      isDestructive
                      onSelect={() => setErasing(chat)}
                    >
                      {copy.deletedChats.erase}
                    </MenuItem>
                  </>
                }
              >
                <div className="flex items-center gap-3 py-2 pr-2 pl-3.5 text-sm">
                  <MessageCircle className="size-4 shrink-0 text-muted-foreground" />
                  <div className="flex min-w-0 flex-1 flex-col">
                    <span className="truncate">{chat.title}</span>
                    <span className="text-xs text-muted-foreground">
                      {copy.deletedChats.deletedAt(momentText(chat.deletedAt ?? 0))}
                    </span>
                  </div>
                  <Button onClick={() => restore(chat)}>{copy.deletedChats.restore}</Button>
                  <IconButton label={copy.deletedChats.erase} onClick={() => setErasing(chat)}>
                    <Trash2 className="size-4" />
                  </IconButton>
                </div>
              </ContextMenu>
            </li>
          ))}
        </ul>
      ) : null}
      {erasing ? (
        <ConfirmDialog
          title={copy.deletedChats.eraseTitle(erasing.title)}
          body={copy.deletedChats.eraseBody}
          action={copy.deletedChats.erase}
          onConfirm={() => erase(erasing)}
          onClose={() => setErasing(null)}
        />
      ) : null}
    </div>
  )
}

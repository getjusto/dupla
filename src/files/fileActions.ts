/** What the person does with the files, and what they are told about it. */
import {useMemo} from 'react'
import {addFiles} from '../chat/composers.ts'
import {copy} from '../copy.ts'
import {app, toAppError} from '../lib/app.ts'
import {useShownChat, useWorkspace} from '../lib/appState.ts'
import {type Attachable, attach} from '../lib/attachments.ts'
import {momentText} from '../lib/dates.ts'
import {fileName} from '../lib/files.ts'
import {notify} from '../lib/notices.ts'
import {toCells} from '../lib/numbers.ts'
import {panel} from '../lib/panelStore.ts'
import {parentOf, RESULTS} from '../lib/references.ts'
import {refreshResults} from '../lib/resultsStore.ts'
import type {FileVersion} from '../types/index.ts'

/** A table on its way to Excel. */
export interface TableSheet {
  name: string
  /** The first row names the columns. */
  hasHead: boolean
  rows: string[][]
}

function tellError(error: unknown) {
  notify({text: copy.errors[toAppError(error).code], isError: true})
}

/** What the person calls a folder. */
export function folderLabel(folder: string): string {
  return folder === RESULTS ? copy.panel.files : fileName(folder)
}

export type FileActions = ReturnType<typeof makeActions>

export function useFileActions(): FileActions {
  const {id} = useWorkspace()
  const chatId = useShownChat() ?? ''
  return useMemo(() => makeActions(id, chatId), [id, chatId])
}

function makeActions(workspaceId: string, chatId: string) {
  /** Changes the files, and shows how they are now even if a part of it failed. */
  const change = async <T>(run: () => Promise<T>): Promise<T | undefined> => {
    try {
      return await run()
    } catch (error) {
      tellError(error)
      return undefined
    } finally {
      await refreshResults(workspaceId, true)
    }
  }

  return {
    addToMessage: (paths: readonly string[]) => addFiles(chatId, paths),

    /** Answers its new path, or `undefined` if it couldn't be. */
    rename: (path: string, name: string) => change(() => app.renameFile(workspaceId, path, name)),

    /** Answers its path. */
    createFolder: (inside: string) =>
      change(() => app.createFolder(workspaceId, inside, copy.files.newFolder)),

    /** Leaves a file as it was. How it is now becomes one more of its versions. */
    restore: (path: string, {id, savedAt}: FileVersion) =>
      change(async () => {
        const before = await app.restoreVersion(workspaceId, path, id)
        notify({
          text: copy.versions.restored(momentText(savedAt)),
          action: {
            label: copy.common.undo,
            run: () => change(() => app.restoreVersion(workspaceId, path, before)),
          },
        })
      }),

    /** To the Trash of the Mac. Nothing is asked: it can come back. */
    remove: (paths: readonly string[]) =>
      change(async () => {
        const deletion = await app.deleteFiles(workspaceId, [...paths])
        notify({
          text: copy.files.removed(paths.length),
          action: {
            label: copy.common.undo,
            run: () => change(() => app.undoDeletion(deletion)),
          },
        })
      }),

    /** What an assistant deleted, as it was. */
    recover: (paths: readonly string[]) =>
      change(async () => {
        const recovered = await app.recoverFiles(workspaceId, [...paths])
        notify({text: copy.chat.recovered(recovered.length)})
      }),

    openOutside: (path: string) =>
      app.openFile(workspaceId, path).catch(() => app.revealFile(workspaceId, path)),

    download: async (paths: readonly string[]) => {
      try {
        const names = await app.downloadFiles(workspaceId, [...paths])
        const [first] = names
        if (!first) return
        notify({
          text: copy.files.downloaded(names.length),
          action: {label: copy.files.show, run: () => app.revealDownload(first)},
        })
      } catch (error) {
        tellError(error)
      }
    },

    copy: (paths: readonly string[]) =>
      app
        .copyFiles(workspaceId, [...paths])
        .then(() => notify({text: copy.files.copied(paths.length)}), tellError),

    share: (paths: readonly string[]) => app.shareFiles(workspaceId, [...paths]).catch(tellError),

    /** Files from outside, to a folder of the results. */
    leave: (attachables: Attachable[], folder: string) => {
      notify({text: copy.files.copying(attachables.length), isBusy: true})
      return change(async () => {
        for (const attachable of attachables)
          await attach(workspaceId, attachable, {inside: folder})
        notify({text: copy.files.left(attachables.length, folderLabel(folder))})
      })
    },

    /** Leaves a page (`print/documents.tsx`) in the files as a PDF. */
    savePdf: (name: string, make: () => string | Promise<string>) => {
      notify({text: copy.print.making, isBusy: true})
      return change(async () => {
        const path = await app.savePdf(workspaceId, name, await make())
        notify({
          text: copy.files.left(1, copy.panel.files),
          action: {label: copy.files.show, run: () => panel.openFiles(chatId, path)},
        })
      })
    },

    print: async (make: () => string | Promise<string>) => {
      try {
        await app.printPage(await make())
      } catch (error) {
        tellError(error)
      }
    },

    /** Tables, as a workbook of Excel. */
    saveWorkbook: (name: string, sheets: readonly TableSheet[]) =>
      change(async () => {
        const path = await app.saveWorkbook(
          workspaceId,
          name,
          sheets.map(({name, hasHead, rows}) => ({name, hasHead, rows: toCells(rows, hasHead)})),
        )
        notify({
          text: copy.files.left(1, copy.panel.files),
          action: {label: copy.files.show, run: () => panel.openFiles(chatId, path)},
        })
      }),

    /** Files that the person sent, to have them with the rest. */
    keep: (paths: readonly string[], folder: string) =>
      change(async () => {
        const kept = await app.keepFiles(workspaceId, [...paths], folder)
        notify({text: copy.files.left(kept.length, folderLabel(folder))})
      }),

    move: (paths: readonly string[], folder: string) => {
      const moving = paths.filter(path => parentOf(path) !== folder)
      if (!moving.length) return
      return change(async () => {
        const moved = await app.moveFiles(workspaceId, moving, folder)
        const undo = () =>
          change(async () => {
            for (const [index, path] of moved.entries()) {
              const before = moving[index] ?? ''
              const [back = ''] = await app.moveFiles(workspaceId, [path], parentOf(before))
              // There it had to get a number.
              if (fileName(back) !== fileName(before)) {
                await app.renameFile(workspaceId, back, fileName(before))
              }
            }
          })
        notify({
          text: copy.files.moved(moved.length, folderLabel(folder)),
          action: {label: copy.common.undo, run: undo},
        })
      })
    },
  }
}

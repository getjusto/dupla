import {ArrowUp, Eraser, Paperclip, X} from 'lucide-react'
import {type ReactNode, useContext, useEffect, useEffectEvent, useRef, useState} from 'react'
import {Button} from '../components/Button.tsx'
import {DropArea, DropLabel} from '../components/DropArea.tsx'
import {FileHandle} from '../components/FileHandle.tsx'
import {MenuItem, MenuSeparator} from '../components/Menu.tsx'
import {Tooltip} from '../components/Tooltip.tsx'
import {copy} from '../copy.ts'
import {useWorkspace} from '../lib/appState.ts'
import {type Attachable, attachablesOf} from '../lib/attachments.ts'
import {draftOf, keepDraft} from '../lib/drafts.ts'
import {MESSAGE_ZONE, useDropZone, useHeldFiles} from '../lib/dropZones.ts'
import {fileName, isImage, useImageUrl} from '../lib/files.ts'
import {useMenuAction} from '../lib/menu.ts'
import {filesIn} from '../lib/references.ts'
import {SaveRequestItem} from '../menus/AnswerItems.tsx'
import {ContextMenu} from '../menus/ContextMenu.tsx'
import {AddItems, AddMenu} from './AddMenu.tsx'
import {ChatContext} from './chatContext.ts'
import {addFiles, registerComposer} from './composers.ts'
import {MentionList, useMentions} from './MentionList.tsx'
import {MessageEditor, type MessageEditorHandle} from './MessageEditor.tsx'
import type {PendingQuestion} from './pendingQuestion.ts'
import {QuestionPanel} from './QuestionPanel.tsx'
import {useStrayInput} from './useStrayInput.ts'

/**
 * The message box, as in T3 Code. While the assistant works it still takes messages, and while it
 * asks something, what is written here is the answer.
 */
export function Composer({
  chatId,
  isRunning = false,
  idea = null,
  question = null,
  lastMessage = null,
  picker,
  onSend,
  onStop,
  onError,
}: {
  /** Keeps what is written apart from the other chats. */
  chatId: string
  isRunning?: boolean
  /** Replaces the text when it changes. */
  idea?: {text: string} | null
  question?: PendingQuestion | null
  /** What the person wrote before: the up arrow brings it back to an empty box. */
  lastMessage?: string | null
  /** Who answers. */
  picker: ReactNode
  /** Answers whether the message was accepted. */
  onSend: (text: string) => Promise<boolean>
  onStop?: () => void
  /** A file couldn't be attached. `null` when the person tries again. */
  onError: (error: unknown) => void
}) {
  const workspace = useWorkspace()
  const [draft, setDraft] = useState(() => draftOf(chatId))
  const [isSending, setIsSending] = useState(false)
  /** Files of the message that are still being copied. */
  const [hasCopies, setHasCopies] = useState(false)
  /** Another one starts without what the last message could undo. */
  const [round, setRound] = useState(0)
  const editor = useRef<MessageEditorHandle>(null)
  const picking = useRef<HTMLInputElement>(null)
  const text = question ? question.answer.custom : draft
  const images = filesIn(text).filter(isImage)

  const held = useHeldFiles()
  const isDropping = held?.over === MESSAGE_ZONE
  useDropZone(MESSAGE_ZONE, {
    onDrop: ({known, attachables}) => {
      if (known.length) editor.current?.addFiles(known)
      else editor.current?.attach(attachables)
      editor.current?.focus()
    },
    onOver: (x, y) => editor.current?.point(x, y),
  })
  useStrayInput(editor)
  useMenuAction('newChat', () => editor.current?.focus())

  useEffect(() => {
    if (idea) editor.current?.setText(idea.text)
    editor.current?.focus()
  }, [idea])

  const addLine = useEffectEvent((added: string) => {
    editor.current?.setText(text.trim() ? `${text.trimEnd()}\n${added}` : added)
    editor.current?.focus()
  })
  const showDraft = useEffectEvent(() => {
    const kept = draftOf(chatId)
    setDraft(kept)
    // What is in the box is the answer to the question: the draft comes after it.
    if (question) return
    editor.current?.setText(kept)
    editor.current?.focus()
  })
  useEffect(
    () =>
      registerComposer(chatId, {
        addLine: text => addLine(text),
        showDraft: () => showDraft(),
        addFiles: paths => {
          editor.current?.addFiles(paths)
          editor.current?.focus()
        },
      }),
    [chatId],
  )

  // An option takes the place of what was written.
  const chosen = question?.answer.chosen
  useEffect(() => {
    if (chosen?.length) editor.current?.setText('')
  }, [chosen])

  const write = (text: string) => {
    if (question) {
      question.write(text)
      return
    }
    setDraft(text)
    keepDraft(chatId, text)
  }

  const hasContent = draft.trim() !== '' || hasCopies
  const canSend = hasContent && !isSending
  const submit = async () => {
    if (question ? !question.canAdvance : !canSend) return
    setIsSending(true)
    // `null` when one couldn't be copied: the person decides if it goes without it.
    const finished = await editor.current?.finishedText()
    if (question) {
      if (typeof finished === 'string') question.advance(finished)
      setIsSending(false)
      return
    }
    const wasAccepted = finished?.trim() ? await onSend(finished.trim()) : false
    setIsSending(false)
    if (wasAccepted) {
      // A new chat is already another one: this box is gone.
      write('')
      setRound(round => round + 1)
    }
  }

  /** What is written after an `@`. Closed with Esc, it is only a letter. */
  const [mention, setMention] = useState<string | null>(null)
  const [closedMention, setClosedMention] = useState<string | null>(null)
  const search = mention !== null && !isStartOf(closedMention, mention) ? mention : null
  const mentions = useMentions(search, {
    onChoose: path => editor.current?.completeMention(path),
    onClose: () => setClosedMention(mention),
  })

  const placeholder = question
    ? question.question.options.length
      ? copy.question.placeholder
      : copy.question.writePlaceholder
    : isRunning
      ? copy.chat.runningPlaceholder
      : copy.chat.placeholder(workspace.name)

  const adding = {
    chatId,
    onPick: () => picking.current?.click(),
    onMention: () => editor.current?.startMention(),
    onAttach: (attachables: Attachable[]) => {
      editor.current?.attach(attachables)
      editor.current?.focus()
    },
    onError,
    onUse: (request: string) => {
      editor.current?.setText(text.trim() ? `${text.trimEnd()}\n${request}` : request)
      editor.current?.focus()
    },
  }
  const actions = (
    <>
      <AddItems {...adding} />
      {text.trim() ? (
        <>
          <MenuSeparator />
          <SaveRequestItem text={text} />
          <MenuItem
            icon={<Eraser className="size-4" />}
            onSelect={() => editor.current?.setText('')}
          >
            {copy.menu.clearMessage}
          </MenuItem>
        </>
      ) : null}
    </>
  )

  return (
    <div className="flex flex-col">
      {held ? <DropArea isOver={isDropping} /> : null}
      <ContextMenu items={actions} fieldItems={actions}>
        <form
          onSubmit={event => {
            event.preventDefault()
            submit()
          }}
          className={`relative flex flex-col rounded-2xl border bg-card shadow-composer transition-[border-color,box-shadow] ${isDropping ? 'z-20 border-primary ring-4 ring-primary/15' : 'border-zinc-950/10 focus-within:border-zinc-950/20'}`}
        >
          {held && isDropping ? (
            <div className="pointer-events-none absolute inset-x-0 bottom-full flex justify-center pb-3">
              <DropLabel icon={<Paperclip className="size-4 shrink-0" />}>
                {held.known.length ? copy.drop.toMessage(held.known.length) : copy.drop.toAttach}
              </DropLabel>
            </div>
          ) : null}
          {search === null ? null : (
            <MentionList
              mentions={mentions}
              search={search}
              onChoose={path => editor.current?.completeMention(path)}
            />
          )}
          {question ? <QuestionPanel pending={question} /> : null}
          {images.length ? (
            <ul role="list" className="flex flex-wrap gap-2 px-3 pt-3">
              {images.map(path => (
                <AttachedImage
                  key={path}
                  path={path}
                  onRemove={() => editor.current?.removeFile(path)}
                />
              ))}
            </ul>
          ) : null}
          <div className="relative max-h-60 overflow-y-auto text-sm leading-relaxed">
            {text || hasCopies ? null : (
              <p
                aria-hidden="true"
                className="pointer-events-none absolute inset-x-0 top-0 truncate px-4 pt-3 text-muted-foreground"
              >
                {placeholder}
              </p>
            )}
            <MessageEditor
              key={question ? `${question.itemId}:${question.index}` : round}
              ref={editor}
              initialText={text}
              placeholder={placeholder}
              onChange={write}
              onSubmit={submit}
              onKeyDown={event => {
                if (!event.shiftKey && mentions.press(event.key)) return true
                if (event.key === 'Escape' && onStop) onStop()
                if (event.key !== 'ArrowUp' || text || !lastMessage || question) return false
                editor.current?.setText(lastMessage)
                return true
              }}
              onMention={text => {
                setMention(text)
                if (text === null) setClosedMention(null)
              }}
              onCopying={isCopying => {
                setHasCopies(isCopying)
                if (isCopying) onError(null)
              }}
              onAttached={path => addFiles(chatId, [path])}
              onAttachFailed={onError}
            />
          </div>
          <div className="flex items-center gap-1 px-2.5 pt-1 pb-2.5">
            <input
              ref={picking}
              type="file"
              multiple
              hidden
              onChange={({target}) => {
                editor.current?.attach(attachablesOf(target.files ?? []))
                editor.current?.focus()
                // The same file can be chosen again.
                target.value = ''
              }}
            />
            <AddMenu {...adding} />
            <div className="min-w-0 flex-1" />
            {question ? (
              <QuestionActions question={question} />
            ) : (
              <>
                {picker}
                {isRunning && onStop && !hasContent ? (
                  <StopButton onStop={onStop} />
                ) : (
                  <button
                    type="submit"
                    aria-label={isRunning ? copy.chat.steer : copy.chat.send}
                    title={isRunning ? copy.chat.steer : copy.chat.send}
                    disabled={!canSend}
                    className="ml-1 flex size-8 shrink-0 items-center justify-center rounded-full bg-primary text-primary-foreground shadow-xs inset-shadow-control transition-[scale] hover:bg-primary/90 active:scale-[0.96] disabled:pointer-events-none disabled:bg-foreground/8 disabled:text-muted-foreground disabled:shadow-none"
                  >
                    <ArrowUp className="size-4" />
                  </button>
                )}
              </>
            )}
            {question && onStop ? <StopButton onStop={onStop} /> : null}
          </div>
        </form>
      </ContextMenu>
    </div>
  )
}

/** Whether `text` goes on from what was written when the list was closed. */
function isStartOf(closed: string | null, text: string): boolean {
  return closed !== null && text.startsWith(closed)
}

/** A picture of the message. Its chip in the text only has its name. */
function AttachedImage({path, onRemove}: {path: string; onRemove: () => void}) {
  const {openFile} = useContext(ChatContext)
  const url = useImageUrl(path)
  return (
    <li className="group relative size-16">
      <FileHandle path={path} onTakeOut={onRemove} className="size-full">
        <button
          type="button"
          title={fileName(path)}
          aria-label={fileName(path)}
          onClick={() => openFile(path)}
          className="block size-full overflow-hidden rounded-lg bg-canvas ring-1 ring-zinc-950/10"
        >
          {url ? (
            <img src={url} alt="" draggable={false} className="size-full object-cover" />
          ) : null}
        </button>
      </FileHandle>
      <button
        type="button"
        aria-label={copy.chat.removeAttachment(fileName(path))}
        title={copy.chat.removeAttachment(fileName(path))}
        onClick={onRemove}
        className="absolute -top-1.5 -right-1.5 flex size-5 items-center justify-center rounded-full bg-foreground text-white opacity-0 shadow-xs group-focus-within:opacity-100 group-hover:opacity-100"
      >
        <X className="size-3" />
      </button>
    </li>
  )
}

function StopButton({onStop}: {onStop: () => void}) {
  return (
    <Tooltip text={copy.chat.stop} keys="Esc">
      <button
        type="button"
        aria-label={copy.chat.stop}
        onClick={onStop}
        className="ml-1 flex size-8 shrink-0 items-center justify-center rounded-full bg-foreground text-white transition-[scale] hover:bg-foreground/85 active:scale-[0.96]"
      >
        <svg width="12" height="12" viewBox="0 0 12 12" fill="currentColor" aria-hidden="true">
          <rect x="2" y="2" width="8" height="8" rx="1.5" />
        </svg>
      </button>
    </Tooltip>
  )
}

function QuestionActions({question}: {question: PendingQuestion}) {
  const action = !question.isLast
    ? copy.question.next
    : question.count > 1
      ? copy.question.submitAll
      : copy.question.submit
  return (
    <>
      {question.index > 0 ? (
        <Button onClick={question.goBack}>{copy.question.previous}</Button>
      ) : null}
      <Button
        type="submit"
        variant="primary"
        disabled={!question.canAdvance}
        className="rounded-full! px-4!"
      >
        {action}
      </Button>
    </>
  )
}

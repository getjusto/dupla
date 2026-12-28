/** What the person has answered so far of a question with several parts. */
import {useState} from 'react'
import type {AskedQuestion} from '../types/index.ts'

export interface DraftAnswer {
  chosen: string[]
  /** Written by the person. It replaces what was chosen. */
  custom: string
}

const NO_ANSWER: DraftAnswer = {chosen: [], custom: ''}

export interface PendingQuestion {
  itemId: string
  question: AskedQuestion
  index: number
  count: number
  answer: DraftAnswer
  /** The current part has an answer. */
  canAdvance: boolean
  isLast: boolean
  choose: (label: string) => void
  write: (text: string) => void
  goBack: () => void
  /**
   * Goes to the next part, or answers when it is the last. `written` is the end of what the
   * person wrote.
   */
  advance: (written?: string) => void
  dismiss: () => void
}

function answered({chosen, custom}: DraftAnswer): string[] {
  return custom.trim() ? [custom.trim()] : chosen
}

/** Keeps the answers of the question of `itemId`, and sends them once all of them are there. */
export function usePendingQuestion(
  pending: {itemId: string; questions: AskedQuestion[]} | null,
  onAnswer: (itemId: string, answers: Record<string, string[]> | null) => void,
): PendingQuestion | null {
  const [state, setState] = useState<{
    itemId: string | null
    index: number
    answers: Record<string, DraftAnswer>
  }>({itemId: null, index: 0, answers: {}})

  if (!pending) return null
  const current =
    state.itemId === pending.itemId ? state : {itemId: pending.itemId, index: 0, answers: {}}
  const question = pending.questions[current.index]
  if (!question) return null
  const answer = current.answers[question.id] ?? NO_ANSWER
  const isLast = current.index === pending.questions.length - 1
  const setAnswer = (answer: DraftAnswer) => {
    const next = {...current, answers: {...current.answers, [question.id]: answer}}
    setState(next)
    return next
  }

  return {
    itemId: pending.itemId,
    question,
    index: current.index,
    count: pending.questions.length,
    answer,
    canAdvance: answered(answer).length > 0,
    isLast,
    choose: label => {
      const {chosen} = answer
      const next = !question.multiSelect
        ? [label]
        : chosen.includes(label)
          ? chosen.filter(known => known !== label)
          : [...chosen, label]
      setAnswer({chosen: next, custom: ''})
    },
    write: custom => setAnswer({...answer, custom}),
    goBack: () => setState({...current, index: Math.max(0, current.index - 1)}),
    advance: written => {
      const {answers: known} =
        written === undefined ? current : setAnswer({...answer, custom: written})
      if (!isLast) {
        setState({...current, answers: known, index: current.index + 1})
        return
      }
      const answers = Object.fromEntries(
        pending.questions.map(({id}) => [id, answered(known[id] ?? NO_ANSWER)]),
      )
      onAnswer(pending.itemId, answers)
    },
    dismiss: () => onAnswer(pending.itemId, null),
  }
}

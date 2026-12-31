import { useLayoutEffect, useState } from "react"
import { createStore, useStore, type StoreApi } from "zustand"
import type { PendingQuestion } from "@/contexts/acp-connections-context"
import { inputDefaults, answerError } from "@/lib/question-input"
import type {
  PendingQuestionState,
  QuestionAnswer,
  QuestionSpec,
} from "@/lib/types"

import {
  buildQuestionAnswers,
  hasQuestionAnswer,
  questionAnswerError,
  questionDateError,
  visibleQuestions,
  type QuestionSelection,
  type SeedSelections,
  type QuestionErrorKey,
} from "@/lib/question-answer"
export { MAX_ANSWER_CHARS } from "@/lib/question-answer"
export type { QuestionSelection, SeedSelections } from "@/lib/question-answer"

export interface QuestionCardProps {
  question: PendingQuestionState
  /** 旧版提问每次渲染都会转换为表单，草稿跟随转换前的请求。 */
  draftOwner?: PendingQuestion
  onAnswer: (questionId: string, answer: QuestionAnswer) => void | Promise<void>
  readOnly?: boolean
  allowSkip?: boolean
  initialSelections?: SeedSelections
  title?: string
  subtitle?: string
}

interface QuestionDraft {
  state: SeedSelections
  active: number
  layout: "form" | "steps"
  review: boolean
  deferred: boolean
  fieldErrors: Record<string, QuestionErrorKey | "">
  submitting: boolean
  error: string | null
}

// 切页会卸载卡片。只让当前窗口仍在等待回答的请求持有草稿，结束后随请求释放。
const drafts = new WeakMap<
  PendingQuestionState | PendingQuestion,
  StoreApi<QuestionDraft>
>()

function useQuestionDraft(props: QuestionCardProps) {
  const owner = props.draftOwner ?? props.question
  const [store] = useState(() => {
    const existing = !props.readOnly && drafts.get(owner)
    if (existing) return existing
    return createStore<QuestionDraft>(() => ({
      state: initialState(props.question.questions, props.initialSelections),
      active: 0,
      layout: initialLayout(props),
      review: false,
      deferred: false,
      fieldErrors: {},
      submitting: false,
      error: null,
    }))
  })
  useLayoutEffect(() => {
    if (!props.readOnly) drafts.set(owner, store)
  }, [owner, props.readOnly, store])
  return store
}

function initialState(
  questions: QuestionSpec[],
  seed?: SeedSelections
): SeedSelections {
  return Object.fromEntries(
    questions.map((question) => [
      question.id,
      seed?.[question.id] ?? inputDefaults(question),
    ])
  )
}

export function useAskQuestion(props: QuestionCardProps) {
  const store = useQuestionDraft(props)
  const draft = useStore(store)
  const { state, active } = draft
  const questions = visibleQuestions(props.question.questions, state)
  const locked = draft.submitting || !!props.readOnly
  const answered = questions.filter((question) =>
    hasQuestionAnswer(question, state[question.id])
  ).length
  const validate = (items = questions) => {
    const fieldErrors = validateQuestions(items, questions, state)
    const first = questions.findIndex((question) => fieldErrors[question.id])
    store.setState({ fieldErrors, active: first >= 0 ? first : active })
    return first < 0
  }
  const update = (
    id: string,
    change: (current: QuestionSelection) => QuestionSelection
  ) => {
    const { state, fieldErrors, submitting } = store.getState()
    if (submitting || props.readOnly) return
    store.setState({
      state: { ...state, [id]: change(state[id]) },
      fieldErrors: { ...fieldErrors, [id]: "" },
    })
  }
  return {
    ...draft,
    questions,
    active: Math.min(active, Math.max(questions.length - 1, 0)),
    setActive: (active: number) => store.setState({ active }),
    setLayout: (layout: QuestionDraft["layout"]) => store.setState({ layout }),
    setReview: (review: boolean) => store.setState({ review }),
    setDeferred: (deferred: boolean) => store.setState({ deferred }),
    validate,
    run: (declined: boolean) => submitQuestion(props, store, declined),
    locked,
    answered,
    select: (question: QuestionSpec, label: string) =>
      update(question.id, (current) => selectOption(current, question, label)),
    type: (question: QuestionSpec, text: string) =>
      update(question.id, (current) => typeAnswer(current, question, text)),
  }
}

function initialLayout(props: QuestionCardProps): "form" | "steps" {
  return (
    props.question.questions[0]?.ui?.layout ??
    (props.question.questions.some((question) => question.input || question.ui)
      ? "form"
      : "steps")
  )
}

function validateQuestions(
  items: QuestionSpec[],
  questions: QuestionSpec[],
  state: SeedSelections
): QuestionDraft["fieldErrors"] {
  return Object.fromEntries(
    items.flatMap((question) => {
      const error =
        questionAnswerError(question, state[question.id]) ||
        (questions.some((item) => item.id === question.ui?.not_before)
          ? questionDateError(question, state)
          : null)
      return error ? [[question.id, error]] : []
    })
  )
}

function typeAnswer(
  current: QuestionSelection,
  question: QuestionSpec,
  text: string
): QuestionSelection {
  return {
    chosen:
      question.multi_select ||
      !(question.secret || question.input ? text : text.trim())
        ? current.chosen
        : [],
    otherText: text,
  }
}

function selectOption(
  current: QuestionSelection,
  question: QuestionSpec,
  label: string
): QuestionSelection {
  const chosen = current.chosen.includes(label)
    ? current.chosen.filter((item) => item !== label)
    : question.multi_select
      ? [...current.chosen, label]
      : [label]
  return { chosen, otherText: question.multi_select ? current.otherText : "" }
}

async function submitQuestion(
  props: QuestionCardProps,
  store: StoreApi<QuestionDraft>,
  declined: boolean
) {
  const { submitting, state } = store.getState()
  if (submitting || props.readOnly) return
  store.setState({ submitting: true, error: null })
  try {
    const answers = declined
      ? []
      : buildQuestionAnswers(props.question.questions, state)
    await props.onAnswer(props.question.question_id, { answers, declined })
    drafts.delete(props.draftOwner ?? props.question)
  } catch (error) {
    store.setState({
      submitting: false,
      error: props.question.questions.some((question) => question.input)
        ? answerError(error, "submitError")
        : "submitError",
    })
  }
}

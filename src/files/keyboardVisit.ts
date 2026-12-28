/** Whether the person came to the files with the keyboard: they go on with it there. */
let isWaiting = false

export function comeWithKeyboard(isByKeyboard = true) {
  isWaiting = isByKeyboard
}

/** Only the first list that asks gets it. */
export function takeKeyboardVisit(): boolean {
  const wasWaiting = isWaiting
  isWaiting = false
  return wasWaiting
}
